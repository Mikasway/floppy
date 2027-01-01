// Plays one scenario of test-achievements.sh: PPSSPP's own rc_client on Floppy's local answers.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <string>

#ifdef _WIN32
#include <direct.h>
#define rmdir _rmdir
#else
#include <unistd.h>
#endif

#include "Core/FloppyAchievements.h"
#include "ext/rcheevos/include/rc_hash.h"

namespace Floppy = FloppyAchievements;

static uint8_t g_ram[2];

static void Check(bool ok, const char *what) {
	if (!ok) {
		printf("FAILED: %s\n", what);
		exit(1);
	}
}

static uint32_t Peek(uint32_t address, uint8_t *buffer, uint32_t size, rc_client_t *) {
	if (address + size > sizeof(g_ram))
		return 0;
	memcpy(buffer, g_ram + address, size);
	return size;
}

static uint64_t g_ms;

static rc_client_t *Play() {
	rc_client_t *client = rc_client_create(Peek, Floppy::Answer);
	rc_client_set_get_time_millisecs_function(client, [](const rc_client_t *) -> rc_clock_t { return (rc_clock_t)g_ms; });
	rc_client_set_event_handler(client, [](const rc_client_event_t *event, rc_client_t *client) { Floppy::Event(event, client); });
	Floppy::Begin(client);
	Check(rc_client_get_user_info(client) != nullptr, "logged in without a network");
	static int result;
	result = -1;
	rc_client_begin_load_game(client, Floppy::Hash().c_str(), [](int r, const char *message, rc_client_t *, void *) {
		result = r;
		if (r)
			printf("%s\n", message);
	}, nullptr);
	Check(result == RC_OK && rc_client_is_game_loaded(client), "the game is loaded");
	return client;
}

static void Frames(rc_client_t *client, uint8_t first, uint8_t second) {
	for (uint8_t on = 0; on < 2; on++) {
		g_ram[0] = on * first;
		g_ram[1] = on * second;
		for (int i = 0; i < 3; i++)
			rc_client_do_frame(client);
	}
}

static std::string Journal(const char *path) {
	std::ifstream in(path, std::ios::binary);
	return std::string(std::istreambuf_iterator<char>(in), {});
}

int main(int argc, char **argv) {
	const std::string scenario = argc > 1 ? argv[1] : "";
	const char *journal = argc > 2 ? argv[2] : "";
	Floppy::Popup popup;
	float in = 0.0f;
	if (scenario == "hash") {
		char hash[33];
		Check(rc_hash_generate_from_file(hash, RC_CONSOLE_PSP, journal) != 0, "rcheevos reads the disc");
		puts(hash);
	} else if (scenario == "absent") {
		Check(!Floppy::Present() && Floppy::Hardcore(), "no game handed over, and hardcore all the same");
	} else if (scenario == "earn") {
		Check(Floppy::Present() && !Floppy::Hardcore(), "the game is handed over");
		rc_client_t *client = Play();
		Check(!Floppy::Shown(10.0, &popup, &in), "a game starts without a word");
		Frames(client, 1, 1);
		Check(Journal(journal).find("\n7 c14070a5334f7439bfaf69d5d8654187 ") != std::string::npos, "7 is in the journal");
		Check(Journal(journal).find("\n8 ") == std::string::npos, "8 was unlocked before: not earned again");
		Check(Floppy::Saying() && Floppy::Shown(10.0, &popup, &in) && in == 0.0f, "the unlock is said");
		Check(!popup.completed && popup.title == "Test unlocked" && popup.number == 5 && popup.badge.find("12345.png") != std::string::npos, "by its name");
		Check(Floppy::Shown(12.0, &popup, &in) && in == 1.0f && !popup.completed, "whole in the middle");
		Check(Floppy::Shown(14.0, &popup, &in) && popup.completed && popup.title == "Test game" && popup.number == 2, "then the game is completed");
		Check(!Floppy::Shown(18.5, &popup, &in) && !Floppy::Saying(), "then nothing");
		// A reset loads the game again in the same session.
		const std::string once = Journal(journal);
		rc_client_unload_game(client);
		rc_client_destroy(client);
		client = Play();
		Frames(client, 1, 1);
		Check(Journal(journal) == once && !Floppy::Saying(), "a reset earns nothing twice");
		rc_client_destroy(client);
	} else if (scenario == "full") {
		// The journal cannot be written at first: a folder is in its place.
		rc_client_t *client = Play();
		Frames(client, 1, 0);
		Check(Floppy::Saying(), "the unlock is said all the same");
		Check(remove(journal) == 0 || rmdir(journal) == 0, "the folder goes");
		g_ms += 5000;
		rc_client_idle(client);
		Check(Journal(journal).find("\n7 ") != std::string::npos, "and it is written later");
		rc_client_destroy(client);
	} else {
		Check(false, "a scenario");
	}
	return 0;
}
