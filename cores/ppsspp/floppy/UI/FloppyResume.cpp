#include <cstdlib>
#include <string>
#include <vector>

#include "Common/File/DirListing.h"
#include "Common/File/FileUtil.h"
#include "Common/Serialize/Serializer.h"
#include "Core/ELF/ParamSFO.h"
#include "Core/System.h"
#include "UI/FloppyResume.h"

bool g_floppyStateRefused = false;

bool FloppyResumeStateEnabled() {
	static const bool enabled = [] {
		const char *value = std::getenv("FLOPPY_PSP_RESUME_STATE");
		return value && std::string_view(value) == "1";
	}();
	return enabled;
}

// Floppy's own state for a game, written when the game is ejected with resume on. Its name does
// not start with "<prefix>_", so no slot list, newest-slot lookup or overwrite ever sees it.
// The prefix comes from the game's PARAM.SFO: one that could leave the folder gets no state.
Path FloppyResumeStatePath(std::string_view gamePrefix) {
	if (gamePrefix.empty() || gamePrefix.find_first_of("/\\") != std::string_view::npos || gamePrefix.find("..") != std::string_view::npos)
		return Path();
	return GetSysDirectory(DIRECTORY_SAVESTATE) / (std::string(gamePrefix) + ".floppy-resume.ppst");
}

// A state older than any of the game's own saves is never resumed: the game was played on without
// it (by slot's PSP core, for one), and resuming it would bring an older session back over them.
bool FloppyResumeStateUsable(const Path &state) {
	File::FileInfo stateInfo;
	const std::string discId = g_paramSFO.GetValueString("DISC_ID");
	if (discId.empty() || !File::GetFileInfo(state, &stateInfo))
		return false;
	std::vector<File::FileInfo> folders;
	File::GetFilesInDir(GetSysDirectory(DIRECTORY_SAVEDATA), &folders, nullptr, 0, discId);
	for (const auto &folder : folders) {
		if (!folder.isDirectory)
			continue;
		std::vector<File::FileInfo> files;
		File::GetFilesInDir(folder.fullName, &files);
		for (const auto &file : files) {
			if (!file.isDirectory && file.mtime > stateInfo.mtime)
				return false;
		}
	}
	return true;
}

// Reading the title compares the file's size with the one its header gives.
bool FloppyResumeStateWritten(const Path &state) {
	std::string title;
	return CChunkFileReader::GetFileTitle(state, &title) == CChunkFileReader::ERROR_NONE;
}
