#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <ctime>
#include <deque>
#include <fstream>
#include <mutex>
#include <set>
#include <sstream>
#include <vector>

#ifdef _WIN32
#include <io.h>
#define fsync _commit
#define fileno _fileno
#else
#include <unistd.h>
#endif

#include "Core/FloppyAchievements.h"

namespace FloppyAchievements {

constexpr double POPUP_S = 4.0;
constexpr double POPUP_SLIDE_S = 0.25;

struct Handoff {
	bool present = false;
	std::string hash;
	std::string journal;
	std::vector<std::string> unlocked;
	std::string set;
};

static std::vector<std::string> Split(const std::string &text, char by) {
	std::vector<std::string> parts;
	std::istringstream in(text);
	for (std::string part; std::getline(in, part, by);) {
		if (!part.empty())
			parts.push_back(part);
	}
	return parts;
}

static bool IsNumber(const std::string &text) {
	return !text.empty() && text.size() < 11 && text.find_first_not_of("0123456789") == std::string::npos;
}

static Handoff Read() {
	Handoff h;
	const char *path = std::getenv("FLOPPY_ACHIEVEMENTS");
	if (!path || !*path)
		return h;
	std::ifstream in(path, std::ios::binary);
	std::string mark, unlocked;
	h.present = std::getline(in, mark) && mark == "floppy-achievements 1" && std::getline(in, h.hash) && h.hash.size() == 32
		&& std::getline(in, h.journal) && !h.journal.empty() && std::getline(in, unlocked) && std::getline(in, h.set) && !h.set.empty();
	h.unlocked = Split(unlocked, ',');
	return h;
}

static const Handoff &Get() {
	static const Handoff handoff = Read();
	return handoff;
}

bool Present() {
	return Get().present;
}

bool Hardcore() {
	static const bool hardcore = [] {
		const char *set = std::getenv("FLOPPY_HARDCORE");
		return set && !strcmp(set, "1");
	}();
	return hardcore;
}

const std::string &Hash() {
	return Get().hash;
}

// A line starts on a new one, and "ok" ends it: one cut short by a power loss or a full card is
// neither read nor in the way of the next.
static bool Write(const std::string &id) {
	FILE *file = fopen(Get().journal.c_str(), "ab");
	if (!file)
		return false;
	bool written = fprintf(file, "\n%s %s %lld ok\n", id.c_str(), Get().hash.c_str(), (long long)time(nullptr)) > 0;
	written = fflush(file) == 0 && written;
	written = fsync(fileno(file)) == 0 && written;
	return fclose(file) == 0 && written;
}

// Unlocked before this launch, and since: a reset asks again.
static std::set<std::string> Unlocked() {
	std::set<std::string> ids(Get().unlocked.begin(), Get().unlocked.end());
	std::ifstream in(Get().journal, std::ios::binary);
	for (std::string line; std::getline(in, line);) {
		const std::vector<std::string> words = Split(line, ' ');
		if (words.size() == 4 && words[1] == Get().hash && words[3] == "ok" && IsNumber(words[0]))
			ids.insert(words[0]);
	}
	return ids;
}

// A parameter of a request's form.
static std::string Parameter(const char *form, const std::string &name) {
	for (const std::string &pair : Split(form ? form : "", '&')) {
		if (!pair.compare(0, name.size() + 1, name + "="))
			return pair.substr(name.size() + 1);
	}
	return "";
}

void Answer(const rc_api_request_t *request, rc_client_server_callback_t callback, void *callback_data, rc_client_t *client) {
	const std::string asked = Parameter(request->post_data, "r");
	std::string body = "{\"Success\":false,\"Error\":\"Not in Floppy\"}";
	int status = 200;
	if (asked == "login2") {
		body = "{\"Success\":true,\"User\":\"Floppy\",\"Token\":\"none\"}";
	} else if (asked == "achievementsets") {
		body = Get().set;
	} else if (asked == "startsession") {
		std::string unlocks;
		for (const std::string &id : Unlocked()) {
			if (IsNumber(id))
				unlocks += (unlocks.empty() ? "{\"ID\":" : ",{\"ID\":") + id + ",\"When\":1}";
		}
		body = "{\"Success\":true,\"Unlocks\":[" + unlocks + "],\"HardcoreUnlocks\":[]}";
	} else if (asked == "awardachievement") {
		const std::string id = Parameter(request->post_data, "a");
		if (IsNumber(id) && Write(id)) {
			body = "{\"Success\":true,\"AchievementID\":" + id + "}";
		} else {
			// rc_client asks again later: the card may have room by then.
			body.clear();
			status = 503;
		}
	} else if (asked == "ping") {
		body = "{\"Success\":true}";
	}
	rc_api_server_response_t response{};
	response.body = body.c_str();
	response.body_length = body.size();
	response.http_status_code = status;
	callback(&response, callback_data);
}

void Begin(rc_client_t *client) {
	rc_client_set_hardcore_enabled(client, 0);
	rc_client_set_encore_mode_enabled(client, 0);
	rc_client_set_unofficial_enabled(client, 0);
	rc_client_begin_login_with_token(client, "Floppy", "none", [](int, const char *, rc_client_t *, void *) {}, nullptr);
}

static std::mutex g_lock;
static std::deque<Popup> g_popups;
static double g_since = -1.0;
static bool g_completed = false;

static void Say(Popup popup) {
	std::lock_guard<std::mutex> guard(g_lock);
	g_popups.push_back(std::move(popup));
}

// Progress, challenges and the rest say nothing: Floppy shows none of them on any console.
void Event(const rc_client_event_t *event, rc_client_t *client) {
	if (event->type != RC_CLIENT_EVENT_ACHIEVEMENT_TRIGGERED)
		return;
	const rc_client_achievement_t *earned = event->achievement;
	Say({ false, earned->title, earned->badge_url ? earned->badge_url : "", (int)earned->points });
	rc_client_user_game_summary_t summary{};
	rc_client_get_user_game_summary(client, &summary);
	const rc_client_game_t *game = rc_client_get_game_info(client);
	// Two earned in one frame are both the last one.
	if (game && !g_completed && summary.num_unlocked_achievements == summary.num_core_achievements) {
		g_completed = true;
		Say({ true, game->title, game->badge_url ? game->badge_url : "", (int)summary.num_core_achievements });
	}
}

bool Saying() {
	std::lock_guard<std::mutex> guard(g_lock);
	return !g_popups.empty();
}

bool Shown(double now, Popup *popup, float *in) {
	std::lock_guard<std::mutex> guard(g_lock);
	if (g_since >= 0.0 && now - g_since >= POPUP_S) {
		g_popups.pop_front();
		g_since = -1.0;
	}
	if (g_popups.empty())
		return false;
	if (g_since < 0.0)
		g_since = now;
	const double age = now - g_since;
	*popup = g_popups.front();
	*in = (float)(std::min({ age, POPUP_S - age, POPUP_SLIDE_S }) / POPUP_SLIDE_S);
	return true;
}

}  // namespace FloppyAchievements
