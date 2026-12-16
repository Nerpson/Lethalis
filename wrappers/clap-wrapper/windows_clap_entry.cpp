// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

// clap-wrapper 0.18.0, unmodified, looks for the CLAP in the standard CLAP
// folders and in CLAP_PATH. It does not look beside the VST3. A host that
// already loaded Lethalis.clap from somewhere else still gets a null factory
// from the VST3, which FL Studio reports as a scan error.
//
// The same wrapper uses an exported clap_entry in this module and then skips
// the search. This file is that entry. It loads Lethalis.clap from the
// directory of this module, which the bundle stages next to Lethalis.vst3.
// Nothing here edits the fetched wrapper.

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <clap/entry.h>

#include <stddef.h>
#include <stdint.h>

// Runs when the host scans the VST3. Not the audio thread.

static HMODULE g_module = nullptr;
static const clap_plugin_entry_t *g_real = nullptr;
static char *g_utf8 = nullptr;

static void heap_free(void *block) {
    if (block != nullptr) {
        HeapFree(GetProcessHeap(), 0, block);
    }
}

static bool copy_ascii_name(wchar_t *dest, size_t dest_cap) {
    const char *name = LETHALIS_CLAP_FILE;
    size_t index = 0;
    for (; name[index] != '\0'; ++index) {
        auto byte = static_cast<unsigned char>(name[index]);
        if (byte > 127 || index + 1 >= dest_cap) {
            return false;
        }
        dest[index] = static_cast<wchar_t>(byte);
    }
    dest[index] = L'\0';
    return index > 0;
}

static wchar_t *sibling_clap_path() {
    HMODULE self = nullptr;
    if (GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                               GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                           reinterpret_cast<LPCWSTR>(&sibling_clap_path), &self) == 0) {
        return nullptr;
    }
    constexpr DWORD cap = 32768;
    auto *path = static_cast<wchar_t *>(HeapAlloc(GetProcessHeap(), 0, cap * sizeof(wchar_t)));
    if (path == nullptr) {
        return nullptr;
    }
    DWORD length = GetModuleFileNameW(self, path, cap);
    if (length == 0 || length >= cap) {
        heap_free(path);
        return nullptr;
    }
    wchar_t *slash = path + length;
    while (slash != path && *slash != L'\\' && *slash != L'/') {
        --slash;
    }
    if (*slash != L'\\' && *slash != L'/') {
        heap_free(path);
        return nullptr;
    }
    wchar_t name[64];
    if (!copy_ascii_name(name, 64)) {
        heap_free(path);
        return nullptr;
    }
    size_t name_len = 0;
    while (name[name_len] != L'\0') {
        ++name_len;
    }
    size_t dir_len = static_cast<size_t>(slash - path) + 1;
    if (dir_len + name_len + 1 > cap) {
        heap_free(path);
        return nullptr;
    }
    for (size_t index = 0; index <= name_len; ++index) {
        slash[1 + index] = name[index];
    }
    return path;
}

static char *wide_to_utf8(const wchar_t *wide) {
    int bytes = WideCharToMultiByte(CP_UTF8, 0, wide, -1, nullptr, 0, nullptr, nullptr);
    if (bytes <= 0) {
        return nullptr;
    }
    auto *utf8 = static_cast<char *>(HeapAlloc(GetProcessHeap(), 0, static_cast<SIZE_T>(bytes)));
    if (utf8 == nullptr) {
        return nullptr;
    }
    if (WideCharToMultiByte(CP_UTF8, 0, wide, -1, utf8, bytes, nullptr, nullptr) != bytes) {
        heap_free(utf8);
        return nullptr;
    }
    return utf8;
}

static void note(const char *text) {
    OutputDebugStringA(text);
    char path[1024];
    DWORD length = GetEnvironmentVariableA("LETHALIS_VST3_LOAD_LOG", path, sizeof path);
    if (length == 0 || length >= sizeof path) {
        return;
    }
    HANDLE file = CreateFileA(path, FILE_APPEND_DATA, FILE_SHARE_READ, nullptr, OPEN_ALWAYS,
                              FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) {
        return;
    }
    DWORD written = 0;
    WriteFile(file, text, static_cast<DWORD>(lstrlenA(text)), &written, nullptr);
    CloseHandle(file);
}

static bool ensure_loaded() {
    if (g_real != nullptr) {
        return true;
    }
    wchar_t *wide = sibling_clap_path();
    if (wide == nullptr) {
        note("Lethalis VST3 could not name the CLAP beside the module\n");
        return false;
    }
    // Altered search finds dependencies beside the CLAP. Some loaders reject
    // that flag, and then the normal search still finds a system CRT.
    HMODULE loaded = LoadLibraryExW(wide, nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (loaded == nullptr) {
        loaded = LoadLibraryW(wide);
    }
    if (loaded == nullptr) {
        char message[128];
        wsprintfA(message, "Lethalis VST3 could not load the CLAP beside the module (%lu)\n",
                  GetLastError());
        note(message);
        char *utf8 = wide_to_utf8(wide);
        if (utf8 != nullptr) {
            note(utf8);
            note("\n");
            heap_free(utf8);
        }
        heap_free(wide);
        return false;
    }
    auto *entry = reinterpret_cast<const clap_plugin_entry_t *>(GetProcAddress(loaded, "clap_entry"));
    if (entry == nullptr || entry->init == nullptr || entry->get_factory == nullptr) {
        OutputDebugStringA("Lethalis VST3 CLAP is missing clap_entry\n");
        FreeLibrary(loaded);
        heap_free(wide);
        return false;
    }
    char *utf8 = wide_to_utf8(wide);
    heap_free(wide);
    if (utf8 == nullptr) {
        FreeLibrary(loaded);
        return false;
    }
    g_module = loaded;
    g_real = entry;
    g_utf8 = utf8;
    return true;
}

static bool CLAP_ABI init_entry(const char * /*wrapper_path*/) {
    // The wrapper passes the VST3 path. The CLAP is given its own path.
    if (!ensure_loaded()) {
        return false;
    }
    if (!g_real->init(g_utf8)) {
        note("Lethalis VST3 CLAP init returned false\n");
        return false;
    }
    return true;
}

static void CLAP_ABI deinit_entry() {
    if (g_real == nullptr || g_module == nullptr) {
        return;
    }
    // Keep g_module mapped. A later init() has to find the same entry.
    g_real->deinit();
}

static const void *CLAP_ABI get_factory_entry(const char *factory_id) {
    if (g_real == nullptr) {
        return nullptr;
    }
    return g_real->get_factory(factory_id);
}

extern "C" CLAP_EXPORT const clap_plugin_entry_t clap_entry = {
    CLAP_VERSION,
    init_entry,
    deinit_entry,
    get_factory_entry,
};
