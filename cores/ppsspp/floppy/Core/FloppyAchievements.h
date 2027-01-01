#pragma once

#include <string>

#include "ext/rcheevos/include/rc_client.h"

// A game slot hands over comes with its RetroAchievements in a file ($FLOPPY_ACHIEVEMENTS, written by
// crates/slot-achievements/src/outside.rs). PPSSPP's own rc_client follows them, and what it asks the
// server is answered here, from that file: no network, no account, no token. What is earned goes to
// a journal on the card, which slot takes in and sends once the game is over.
// Needs only rcheevos, so test-achievements.sh can run it without PPSSPP.
namespace FloppyAchievements {

// slot left this game's achievements. The player's own account in PPSSPP is then left alone.
bool Present();
// Floppy's hardcore mode, with or without achievements. rc_client itself stays in softcore: that is
// how Floppy sends every unlock.
bool Hardcore();
// The game's hash, made by slot from the same file.
const std::string &Hash();

// The client, set for Floppy and logged in as nobody.
void Begin(rc_client_t *client);
// rc_client's server.
void Answer(const rc_api_request_t *request, rc_client_server_callback_t callback, void *callback_data, rc_client_t *client);
// rc_client's events.
void Event(const rc_client_event_t *event, rc_client_t *client);

// What an unlock says, one at a time.
struct Popup {
	bool completed = false;
	std::string title;  // the achievement, or the game once it has them all
	std::string badge;  // a file on the card
	int number = 0;     // its points, or how many achievements the game has
};
bool Saying();
// The popup to draw at `now` (seconds), and how far in it is, 0 to 1. False when there is none.
bool Shown(double now, Popup *popup, float *in);

}  // namespace FloppyAchievements
