// SPDX-FileCopyrightText: 2026 Nicolas Jullien <nicolas.jullien.nj@gmail.com>
// SPDX-FileCopyrightText: 2026 The Lethalis contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

// Load one VST3 module and print the factory vendor.
// Exit 0 when the vendor is non-empty. A null factory exits 3.
// Built with mingw and run under Wine by tools/ci-windows-x64.sh.

#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef void *(__stdcall *GetFactoryFn)(void);
typedef int(__stdcall *GetFactoryInfoFn)(void *self, void *info);
typedef int(__stdcall *CountClassesFn)(void *self);

struct FactoryInfo {
    char vendor[64];
    char url[256];
    char email[128];
    int flags;
};

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: windows-vst3-factory <module>\n");
        return 2;
    }
    HMODULE mod = LoadLibraryA(argv[1]);
    if (!mod) {
        printf("LOAD_FAIL %lu\n", GetLastError());
        return 1;
    }
    printf("LOAD_OK\n");
    GetFactoryFn get = (GetFactoryFn)GetProcAddress(mod, "GetPluginFactory");
    if (!get) {
        printf("NO_FACTORY_EXPORT %lu\n", GetLastError());
        return 1;
    }
    printf("EXPORT_OK\n");
    void *factory = get();
    printf("FACTORY %p\n", factory);
    if (!factory) {
        return 3;
    }
    void **vt = *(void ***)factory;
    struct FactoryInfo info;
    memset(&info, 0, sizeof info);
    GetFactoryInfoFn info_fn = (GetFactoryInfoFn)vt[3];
    int rc = info_fn(factory, &info);
    CountClassesFn count_fn = (CountClassesFn)vt[4];
    int count = count_fn(factory);
    printf("INFO rc=%d classes=%d vendor=%s url=%s email=%s\n", rc, count, info.vendor, info.url,
           info.email);
    return info.vendor[0] ? 0 : 4;
}
