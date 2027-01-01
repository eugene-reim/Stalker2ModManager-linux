// S2MM VFS - a per-process union filesystem for Wine/Proton.
//
// MO2-style semantics without mounts: every path below S2MM_VFS_ROOT is
// resolved as
//
//     upper (Overwrite)  >  layer (merged mod farm)  >  real game folder
//
// Reads follow Overwrite > merged mod layer > real game folder. Writes follow
// MO2/USVFS routing: existing Overwrite files are updated in place, existing
// mod-layer files are written through to the winning mod source, base-game-only
// files are copied up into Overwrite so the original stays intact, and new
// paths are created in Overwrite. Deletions become whiteouts. The real game
// folder is never modified, so GOG sees the original volume and DLC stays
// owned.
//
// Environment:
//   S2MM_VFS_ROOT        absolute path of the real game directory
//   S2MM_VFS_UPPER       writable Overwrite directory (root-keyed layout)
//   S2MM_VFS_LAYER       read-only merged mod layer
//   S2MM_VFS_UPPER_ROOTS '|'-separated virtual-prefix=root-folder mappings
//   S2MM_VFS_ALIAS       '|'-separated additional path prefixes for ROOT
//                        (e.g. <prefix>/dosdevices/c:/GOG Games/STALKER2)
//   S2MM_VFS_REDIRECTS   '|'-separated absolute host path redirects from=to
//   S2MM_VFS_LOG         optional debug log file
//
// The shim is intentionally self-contained and has no S2MM dependencies.

#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

#ifndef PATH_MAX
#define PATH_MAX 4096
#endif
#define PMAX (PATH_MAX * 2)

// ---------------------------------------------------------------------------
// real libc entry points
// ---------------------------------------------------------------------------

typedef int (*open_fn)(const char *, int, ...);
typedef int (*openat_fn)(int, const char *, int, ...);
typedef FILE *(*fopen_fn)(const char *, const char *);
typedef FILE *(*freopen_fn)(const char *, const char *, FILE *);
typedef int (*stat_fn)(const char *, struct stat *);
typedef int (*stat64_fn)(const char *, struct stat64 *);
typedef int (*fstatat_fn)(int, const char *, struct stat *, int);
typedef int (*fstatat64_fn)(int, const char *, struct stat64 *, int);
typedef int (*access_fn)(const char *, int);
typedef int (*faccessat_fn)(int, const char *, int, int);
typedef DIR *(*opendir_fn)(const char *);
typedef DIR *(*fdopendir_fn)(int);
typedef struct dirent *(*readdir_fn)(DIR *);
typedef struct dirent64 *(*readdir64_fn)(DIR *);
typedef int (*closedir_fn)(DIR *);
typedef void (*rewinddir_fn)(DIR *);
typedef long (*telldir_fn)(DIR *);
typedef void (*seekdir_fn)(DIR *, long);
typedef int (*mkdir_fn)(const char *, mode_t);
typedef int (*mkdirat_fn)(int, const char *, mode_t);
typedef int (*rmdir_fn)(const char *);
typedef int (*unlink_fn)(const char *);
typedef int (*unlinkat_fn)(int, const char *, int);
typedef int (*rename_fn)(const char *, const char *);
typedef int (*renameat_fn)(int, const char *, int, const char *);
typedef int (*link_fn)(const char *, const char *);
typedef int (*linkat_fn)(int, const char *, int, const char *, int);
typedef int (*symlink_fn)(const char *, const char *);
typedef int (*symlinkat_fn)(const char *, int, const char *);
typedef ssize_t (*readlink_fn)(const char *, char *, size_t);
typedef ssize_t (*readlinkat_fn)(int, const char *, char *, size_t);
typedef int (*chmod_fn)(const char *, mode_t);
typedef int (*fchmodat_fn)(int, const char *, mode_t, int);
typedef int (*chown_fn)(const char *, uid_t, gid_t);
typedef int (*lchown_fn)(const char *, uid_t, gid_t);
typedef int (*fchownat_fn)(int, const char *, uid_t, gid_t, int);
typedef int (*truncate_fn)(const char *, off_t);
typedef int (*truncate64_fn)(const char *, __off64_t);
typedef int (*utimensat_fn)(int, const char *, const struct timespec[2], int);
typedef char *(*realpath_fn)(const char *, char *);
typedef int (*scandir_fn)(const char *, struct dirent ***, int (*)(const struct dirent *),
                          int (*)(const struct dirent **, const struct dirent **));
typedef int (*statx_fn)(int, const char *, int, unsigned int, struct statx *);
typedef ssize_t (*getdents64_fn)(int, void *, size_t);
typedef ssize_t (*getdents_fn)(int, void *, size_t);

static open_fn r_open;
static openat_fn r_openat;
static fopen_fn r_fopen;
static freopen_fn r_freopen;
static stat_fn r_stat, r_lstat;
static stat64_fn r_stat64, r_lstat64;
static fstatat_fn r_fstatat;
static fstatat64_fn r_fstatat64;
static access_fn r_access;
static faccessat_fn r_faccessat;
static opendir_fn r_opendir;
static fdopendir_fn r_fdopendir;
static readdir_fn r_readdir;
static readdir64_fn r_readdir64;
static closedir_fn r_closedir;
static rewinddir_fn r_rewinddir;
static telldir_fn r_telldir;
static seekdir_fn r_seekdir;
static mkdir_fn r_mkdir;
static mkdirat_fn r_mkdirat;
static rmdir_fn r_rmdir;
static unlink_fn r_unlink;
static unlinkat_fn r_unlinkat;
static rename_fn r_rename;
static renameat_fn r_renameat;
static link_fn r_link;
static linkat_fn r_linkat;
static symlink_fn r_symlink;
static symlinkat_fn r_symlinkat;
static readlink_fn r_readlink;
static readlinkat_fn r_readlinkat;
static chmod_fn r_chmod;
static fchmodat_fn r_fchmodat;
static chown_fn r_chown;
static lchown_fn r_lchown;
static fchownat_fn r_fchownat;
static truncate_fn r_truncate;
static truncate64_fn r_truncate64;
static utimensat_fn r_utimensat;
static realpath_fn r_realpath;
static statx_fn r_statx;
static getdents64_fn r_getdents64;
static getdents_fn r_getdents;

// ---------------------------------------------------------------------------
// configuration
// ---------------------------------------------------------------------------

static pthread_once_t g_once = PTHREAD_ONCE_INIT;
static int g_enabled;
static char g_root[PMAX];
static char g_physical_root[PMAX];
static char g_upper[PMAX];
static char g_upper_real[PMAX];
static char g_layer[PMAX];
static char g_layer_real[PMAX];
static char g_whiteout[PMAX];
static char g_aliases[8][PMAX];
static int g_alias_count;
#define S2MM_MAX_REDIRECTS 8
static char g_redirect_from[S2MM_MAX_REDIRECTS][PMAX];
static char g_redirect_to[S2MM_MAX_REDIRECTS][PMAX];
static char g_redirect_from_real[S2MM_MAX_REDIRECTS][PMAX];
static char g_redirect_to_real[S2MM_MAX_REDIRECTS][PMAX];
static int g_redirect_count;
static int g_log_fd = -1;
static pthread_mutex_t g_wo_lock = PTHREAD_MUTEX_INITIALIZER;

struct wnode {
    char *rel;
    struct wnode *next;
};
static struct wnode *g_whiteouts;
static struct timespec g_wo_stamp;
static int g_wo_stamp_valid;

#define S2MM_MAX_UPPER_ROOTS 8
#define S2MM_UPPER_ROOT_DEFAULT \
    "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"

struct upper_root_rule {
    char virt[PMAX];
    char phys[128];
};
static struct upper_root_rule g_upper_rules[S2MM_MAX_UPPER_ROOTS];
static int g_upper_rule_count;

static int has_internal_component(const char *rel);
static int parse_redirects(const char *value);
static int resolve_drive_alias(const char *norm, char *out);

static int valid_phys_folder(const char *name) {
    size_t n = strlen(name);
    if (n == 0 || n >= sizeof(g_upper_rules[0].phys)) return 0;
    if (!strcmp(name, ".") || !strcmp(name, "..")) return 0;
    if (strchr(name, '/') || strchr(name, '\\') || strchr(name, ':')) return 0;
    if (!strncasecmp(name, ".s2mm-", 6)) return 0;
    return 1;
}

static int valid_virtual_prefix(const char *virt) {
    size_t len = strlen(virt);
    if (len == 0) return 1;
    if (virt[0] == '/' || strchr(virt, '\\')) return 0;
    if (virt[len - 1] == '/') return 0;
    const char *p = virt;
    while (*p) {
        const char *q = strchr(p, '/');
        size_t n = q ? (size_t)(q - p) : strlen(p);
        if (n == 0) return 0;
        if ((n == 1 && p[0] == '.') || (n == 2 && p[0] == '.' && p[1] == '.'))
            return 0;
        if (n >= 6 && !strncasecmp(p, ".s2mm-", 6)) return 0;
        if (!q) break;
        p = q + 1;
    }
    return strlen(virt) < PMAX;
}

static int parse_upper_roots(const char *value) {
    g_upper_rule_count = 0;
    if (!value || !*value) value = S2MM_UPPER_ROOT_DEFAULT;
    char tmp[PMAX * 2];
    if (strlen(value) >= sizeof tmp) return 0;
    snprintf(tmp, sizeof tmp, "%s", value);
    char *save = NULL;
    int has_fallback = 0;
    for (char *part = strtok_r(tmp, "|", &save); part;
         part = strtok_r(NULL, "|", &save)) {
        if (!*part) continue;
        char *eq = strchr(part, '=');
        if (!eq) return 0;
        *eq = 0;
        const char *virt = part;
        const char *phys = eq + 1;
        if (!valid_virtual_prefix(virt) || !valid_phys_folder(phys)) return 0;
        if (!*virt) {
            if (has_fallback) return 0;
            has_fallback = 1;
        }
        for (int i = 0; i < g_upper_rule_count; i++) {
            if (!strcasecmp(virt, g_upper_rules[i].virt) ||
                !strcasecmp(phys, g_upper_rules[i].phys))
                return 0;
        }
        if (g_upper_rule_count >= S2MM_MAX_UPPER_ROOTS) return 0;
        snprintf(g_upper_rules[g_upper_rule_count].virt, PMAX, "%s", virt);
        snprintf(g_upper_rules[g_upper_rule_count].phys,
                 sizeof(g_upper_rules[g_upper_rule_count].phys), "%s", phys);
        g_upper_rule_count++;
    }
    if (g_upper_rule_count == 0) return 0;
    if (!has_fallback) {
        for (int i = 0; i < g_upper_rule_count; i++) {
            if (!strcasecmp("GameRoot", g_upper_rules[i].phys)) return 0;
        }
        if (g_upper_rule_count >= S2MM_MAX_UPPER_ROOTS) return 0;
        g_upper_rules[g_upper_rule_count].virt[0] = 0;
        snprintf(g_upper_rules[g_upper_rule_count].phys,
                 sizeof(g_upper_rules[g_upper_rule_count].phys), "%s", "GameRoot");
        g_upper_rule_count++;
    }
    return 1;
}

static void load_syms(void) {
#define LOAD(name, type) *(void **)(&r_##name) = dlsym(RTLD_NEXT, #name)
    LOAD(open, open_fn);
    LOAD(openat, openat_fn);
    LOAD(fopen, fopen_fn);
    LOAD(freopen, freopen_fn);
    LOAD(stat, stat_fn);
    LOAD(lstat, stat_fn);
    LOAD(stat64, stat64_fn);
    LOAD(lstat64, stat64_fn);
    LOAD(fstatat, fstatat_fn);
    LOAD(fstatat64, fstatat64_fn);
    LOAD(access, access_fn);
    LOAD(faccessat, faccessat_fn);
    LOAD(opendir, opendir_fn);
    LOAD(fdopendir, fdopendir_fn);
    LOAD(readdir, readdir_fn);
    LOAD(readdir64, readdir64_fn);
    LOAD(closedir, closedir_fn);
    LOAD(rewinddir, rewinddir_fn);
    LOAD(telldir, telldir_fn);
    LOAD(seekdir, seekdir_fn);
    LOAD(mkdir, mkdir_fn);
    LOAD(mkdirat, mkdirat_fn);
    LOAD(rmdir, rmdir_fn);
    LOAD(unlink, unlink_fn);
    LOAD(unlinkat, unlinkat_fn);
    LOAD(rename, rename_fn);
    LOAD(renameat, renameat_fn);
    LOAD(link, link_fn);
    LOAD(linkat, linkat_fn);
    LOAD(symlink, symlink_fn);
    LOAD(symlinkat, symlinkat_fn);
    LOAD(readlink, readlink_fn);
    LOAD(readlinkat, readlinkat_fn);
    LOAD(chmod, chmod_fn);
    LOAD(fchmodat, fchmodat_fn);
    LOAD(chown, chown_fn);
    LOAD(lchown, lchown_fn);
    LOAD(fchownat, fchownat_fn);
    LOAD(truncate, truncate_fn);
    LOAD(truncate64, truncate64_fn);
    LOAD(utimensat, utimensat_fn);
    LOAD(realpath, realpath_fn);
    LOAD(statx, statx_fn);
    LOAD(getdents64, getdents64_fn);
    LOAD(getdents, getdents_fn);
#undef LOAD
}

static void strip_slash(char *p) {
    size_t n = strlen(p);
    while (n > 1 && p[n - 1] == '/') p[--n] = 0;
}

static void read_alias_list(const char *key, char out[][PMAX], int *count, int max) {
    const char *v = getenv(key);
    if (!v) return;
    char tmp[PMAX * 4];
    snprintf(tmp, sizeof tmp, "%s", v);
    char *save = NULL;
    for (char *part = strtok_r(tmp, "|", &save); part && *count < max;
         part = strtok_r(NULL, "|", &save)) {
        if (!*part) continue;
        if (part[0] != '/') continue;
        snprintf(out[*count], PMAX, "%s", part);
        strip_slash(out[*count]);
        (*count)++;
    }
}

static void add_whiteout_node(const char *rel);

struct scan_entry {
    char name[NAME_MAX + 1];
    unsigned char type;
};

// Internal scans must not lose entries to legacy 32-bit readdir EOVERFLOW on
// high inodes. Use readdir64 whenever libc provides it and fall back to
// readdir only when it is unavailable.
static int scan_next(DIR *d, struct scan_entry *out) {
    if (r_readdir64) {
        struct dirent64 *e = r_readdir64(d);
        if (!e) return 0;
        snprintf(out->name, sizeof out->name, "%s", e->d_name);
        out->type = e->d_type;
        return 1;
    }
    if (r_readdir) {
        struct dirent *e = r_readdir(d);
        if (!e) return 0;
        snprintf(out->name, sizeof out->name, "%s", e->d_name);
        out->type = e->d_type;
        return 1;
    }
    return 0;
}

static void scan_whiteouts(void) {
    // Read upper/.s2mm-whiteout recursively (it is a small tree).
    char stack[64][PMAX];
    int sp = 0;
    snprintf(stack[sp++], PMAX, "%s", g_whiteout);
    while (sp > 0) {
        char dir[PMAX];
        snprintf(dir, sizeof dir, "%s", stack[--sp]);
        DIR *d = r_opendir ? r_opendir(dir) : NULL;
        if (!d) continue;
        struct scan_entry e;
        while (scan_next(d, &e)) {
            if (!strcmp(e.name, ".") || !strcmp(e.name, "..")) continue;
            char full[PMAX];
            snprintf(full, sizeof full, "%s/%s", dir, e.name);
            struct stat64 st;
            if (r_lstat64 && r_lstat64(full, &st) != 0) continue;
            if (S_ISDIR(st.st_mode)) {
                if (sp < 64) snprintf(stack[sp++], PMAX, "%s", full);
            } else {
                const char *rel = full + strlen(g_whiteout);
                while (*rel == '/') rel++;
                if (*rel) add_whiteout_node(rel);
            }
        }
        r_closedir(d);
    }
}

static void init_once(void) {
    load_syms();
    const char *root = getenv("S2MM_VFS_ROOT");
    const char *upper = getenv("S2MM_VFS_UPPER");
    const char *layer = getenv("S2MM_VFS_LAYER");
    const char *log = getenv("S2MM_VFS_LOG");
    if (log && *log && r_open) g_log_fd = r_open(log, O_WRONLY | O_CREAT | O_APPEND, 0644);
    if (!root || !upper || !layer || root[0] != '/' || upper[0] != '/' || layer[0] != '/') {
        g_enabled = 0;
        return;
    }
    if (!parse_upper_roots(getenv("S2MM_VFS_UPPER_ROOTS"))) {
        g_enabled = 0;
        return;
    }
    if (!parse_redirects(getenv("S2MM_VFS_REDIRECTS"))) {
        g_enabled = 0;
        return;
    }
    snprintf(g_root, sizeof g_root, "%s", root);
    snprintf(g_upper, sizeof g_upper, "%s", upper);
    snprintf(g_layer, sizeof g_layer, "%s", layer);
    strip_slash(g_root);
    if (r_realpath && r_realpath(g_root, g_physical_root))
        strip_slash(g_physical_root);
    else
        g_physical_root[0] = '\0';
    strip_slash(g_upper);
    strip_slash(g_layer);
    if (r_realpath && r_realpath(g_upper, g_upper_real))
        strip_slash(g_upper_real);
    else
        g_upper_real[0] = '\0';
    if (r_realpath && r_realpath(g_layer, g_layer_real))
        strip_slash(g_layer_real);
    else
        g_layer_real[0] = '\0';
    snprintf(g_whiteout, sizeof g_whiteout, "%s/.s2mm-whiteout", g_upper);
    read_alias_list("S2MM_VFS_ALIAS", g_aliases, &g_alias_count, 8);
    g_enabled = 1;
    scan_whiteouts();
}

static void ensure_init(void) {
    pthread_once(&g_once, init_once);
}

static void vlog(const char *fmt, ...) {
    if (g_log_fd < 0) return;
    char buf[PMAX + 128];
    int n = snprintf(buf, sizeof buf, "[%d] ", (int)getpid());
    va_list ap;
    va_start(ap, fmt);
    n += vsnprintf(buf + n, sizeof buf - (size_t)n, fmt, ap);
    va_end(ap);
    if (n > 0) {
        ssize_t ignored = write(g_log_fd, buf, (size_t)n);
        (void)ignored;
    }
}

// ---------------------------------------------------------------------------
// paths
// ---------------------------------------------------------------------------

static int normalize_path(const char *in, char *out, size_t outsz) {
    if (!in || in[0] != '/') return 0;
    size_t o = 0;
    out[o++] = '/';
    const char *p = in;
    while (*p) {
        while (*p == '/') p++;
        if (!*p) break;
        const char *s = p;
        while (*p && *p != '/') p++;
        size_t n = (size_t)(p - s);
        if (n == 1 && s[0] == '.') continue;
        if (n == 2 && s[0] == '.' && s[1] == '.') {
            if (o > 1) {
                while (o > 1 && out[o - 1] != '/') o--;
                if (o > 1) o--;
                if (o == 0) out[o++] = '/';
            }
            continue;
        }
        if (o > 1) {
            if (o + 1 >= outsz) return 0;
            out[o++] = '/';
        }
        if (o + n >= outsz) return 0;
        memcpy(out + o, s, n);
        o += n;
    }
    if (o == 0) out[o++] = '/';
    out[o] = 0;
    return 1;
}

static int match_prefix(const char *path, const char *prefix, const char **rel) {
    size_t n = strlen(prefix);
    if (strncmp(path, prefix, n) != 0) return 0;
    if (path[n] == '/') {
        *rel = path + n + 1;
        return 1;
    }
    if (path[n] == 0) {
        *rel = path + n;
        return 1;
    }
    return 0;
}

static void join_path(char *out, const char *base, const char *rel) {
    if (rel && *rel)
        snprintf(out, PMAX, "%s/%s", base, rel);
    else
        snprintf(out, PMAX, "%s", base);
}

// Resolve symlinks in the existing prefix of a host path while retaining any
// missing trailing components. Redirect entries and incoming paths can then
// match even when the prefix is reached through a symlinked path spelling.
static int canonical_host_path(const char *path, char *out) {
    char norm[PMAX];
    if (!normalize_path(path, norm, PMAX)) return 0;
    if (r_realpath && r_realpath(norm, out)) {
        strip_slash(out);
        return 1;
    }
    char prefix[PMAX];
    size_t norm_len = strlen(norm);
    if (norm_len >= PMAX) return 0;
    memcpy(prefix, norm, norm_len + 1);
    char suffix[PMAX];
    suffix[0] = 0;
    for (;;) {
        char *slash = strrchr(prefix, '/');
        if (!slash) return 0;
        size_t slash_idx = (size_t)(slash - prefix);
        if (slash_idx == 0) {
            size_t component_len = strlen(prefix + 1);
            size_t suffix_len = strlen(suffix);
            size_t total = component_len + (suffix_len ? 1 + suffix_len : 0);
            if (1 + total >= PMAX) return 0;
            out[0] = '/';
            size_t pos = 1;
            if (component_len) {
                memcpy(out + pos, prefix + 1, component_len);
                pos += component_len;
            }
            if (suffix_len) {
                out[pos++] = '/';
                memcpy(out + pos, suffix, suffix_len);
                pos += suffix_len;
            }
            out[pos] = 0;
            return 1;
        }
        const char *component = slash + 1;
        size_t component_len = strlen(component);
        *slash = 0;
        if (component_len > 0) {
            size_t suffix_len = strlen(suffix);
            size_t combined_len = component_len + (suffix_len ? 1 + suffix_len : 0);
            if (combined_len >= PMAX) return 0;
            char combined[PMAX];
            memcpy(combined, component, component_len);
            if (suffix_len) {
                combined[component_len] = '/';
                memcpy(combined + component_len + 1, suffix, suffix_len);
            }
            combined[combined_len] = 0;
            memcpy(suffix, combined, combined_len + 1);
        }
        if (r_realpath && r_realpath(prefix, out)) {
            strip_slash(out);
            size_t suffix_len = strlen(suffix);
            if (suffix_len) {
                size_t out_len = strlen(out);
                if (out_len + 1 + suffix_len >= PMAX) return 0;
                out[out_len] = '/';
                memcpy(out + out_len + 1, suffix, suffix_len);
                out[out_len + 1 + suffix_len] = 0;
            }
            return 1;
        }
    }
}

// Parse the generic host path redirect map. Malformed entries disable the shim
// (like malformed upper-root mappings) so no accidental global redirection can
// happen. Entries are absolute host paths separated by '=' and '|'.
static int parse_redirects(const char *value) {
    g_redirect_count = 0;
    if (!value || !*value) return 1;
    if (strlen(value) >= PMAX * 2) return 0;
    char tmp[PMAX * 2];
    snprintf(tmp, sizeof tmp, "%s", value);
    char *save = NULL;
    for (char *part = strtok_r(tmp, "|", &save); part;
         part = strtok_r(NULL, "|", &save)) {
        if (!*part) continue;
        char *eq = strchr(part, '=');
        if (!eq || strchr(eq + 1, '=')) return 0;
        *eq = 0;
        const char *from = part;
        const char *to = eq + 1;
        if (!*from || !*to) return 0;
        if (from[0] != '/' || to[0] != '/') return 0;
        char nf[PMAX], nt[PMAX];
        if (!normalize_path(from, nf, PMAX) || !normalize_path(to, nt, PMAX))
            return 0;
        strip_slash(nf);
        strip_slash(nt);
        if (!strcmp(nf, "/") || !strcmp(nt, "/")) return 0;
        if (!strcmp(nf, nt)) return 0;
        char cf[PMAX], ct[PMAX];
        if (!canonical_host_path(nf, cf) || !canonical_host_path(nt, ct))
            return 0;
        strip_slash(cf);
        strip_slash(ct);
        if (!strcmp(cf, "/") || !strcmp(ct, "/")) return 0;
        if (!strcmp(cf, ct)) return 0;
        if (g_redirect_count >= S2MM_MAX_REDIRECTS) return 0;
        for (int i = 0; i < g_redirect_count; i++) {
            if (!strcmp(g_redirect_from[i], nf) ||
                !strcmp(g_redirect_from[i], cf) ||
                !strcmp(g_redirect_from_real[i], nf) ||
                !strcmp(g_redirect_from_real[i], cf))
                return 0;
        }
        snprintf(g_redirect_from[g_redirect_count], PMAX, "%s", nf);
        snprintf(g_redirect_to[g_redirect_count], PMAX, "%s", nt);
        snprintf(g_redirect_from_real[g_redirect_count], PMAX, "%s", cf);
        snprintf(g_redirect_to_real[g_redirect_count], PMAX, "%s", ct);
        g_redirect_count++;
    }
    return 1;
}

static int redirect_match_norm(const char *norm, char *out) {
    for (int i = 0; i < g_redirect_count; i++) {
        const char *rel = NULL;
        if (match_prefix(norm, g_redirect_from[i], &rel)) {
            join_path(out, g_redirect_to[i], rel);
            return 1;
        }
        if (match_prefix(norm, g_redirect_from_real[i], &rel)) {
            join_path(out, g_redirect_to_real[i], rel);
            return 1;
        }
    }
    return 0;
}

// Hot paths inside the virtual filesystem cannot match host redirect entries
// unless a lexical match already succeeded, so skip realpath resolution there.
static int path_is_vfs_owned(const char *norm) {
    const char *rel = NULL;
    if (g_root[0] && match_prefix(norm, g_root, &rel)) return 1;
    if (g_physical_root[0] && match_prefix(norm, g_physical_root, &rel)) return 1;
    for (int i = 0; i < g_alias_count; i++)
        if (match_prefix(norm, g_aliases[i], &rel)) return 1;
    if (g_layer[0] && match_prefix(norm, g_layer, &rel)) return 1;
    if (g_layer_real[0] && match_prefix(norm, g_layer_real, &rel)) return 1;
    if (g_upper[0] && match_prefix(norm, g_upper, &rel)) return 1;
    if (g_upper_real[0] && match_prefix(norm, g_upper_real, &rel)) return 1;
    return 0;
}

// Rewrite an absolute host path through the redirect map. Returns 1 when a
// source prefix matched and `out` receives the mapped target path.
static int redirect_host_path(const char *path, char *out) {
    if (!g_redirect_count || !path || path[0] != '/') return 0;
    char norm[PMAX];
    if (!normalize_path(path, norm, PMAX)) return 0;
    if (redirect_match_norm(norm, out)) {
        vlog("R %s -> %s\n", path, out);
        return 1;
    }
    // Address the redirect source through a Wine drive mapping spelling.
    char resolved[PMAX];
    if (resolve_drive_alias(norm, resolved) &&
        redirect_match_norm(resolved, out)) {
        vlog("R %s -> %s\n", path, out);
        return 1;
    }
    if (path_is_vfs_owned(norm)) return 0;
    char canon[PMAX];
    if (canonical_host_path(norm, canon) && strcmp(canon, norm) != 0 &&
        redirect_match_norm(canon, out)) {
        vlog("R %s -> %s\n", path, out);
        return 1;
    }
    return 0;
}

static int build_abs(int dirfd, const char *path, char *out);

static const char *redirect_or(const char *path, char *buf) {
    if (!g_redirect_count || !path) return path;
    if (path[0] == '/') return redirect_host_path(path, buf) ? buf : path;
    char abs[PMAX];
    if (build_abs(AT_FDCWD, path, abs) != 0) return path;
    return redirect_host_path(abs, buf) ? buf : path;
}

static int fd_path(int fd, char *out) {
    char link[64];
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t n = r_readlink ? r_readlink(link, out, PMAX - 1) : -1;
    if (n <= 0) return -1;
    out[n] = 0;
    return 0;
}

static int build_abs(int dirfd, const char *path, char *out) {
    if (!path) return -1;
    if (path[0] == '/') {
        snprintf(out, PMAX, "%s", path);
        return 0;
    }
    char base[PMAX];
    if (dirfd == AT_FDCWD) {
        if (!getcwd(base, sizeof base)) return -1;
    } else if (fd_path(dirfd, base) != 0) {
        return -1;
    }
    int len = snprintf(out, PMAX, "%s/%s", base, path);
    return len >= 0 && len < PMAX ? 0 : -1;
}

// Empty *at paths carry AT_EMPTY_PATH/fd semantics, and relative paths from a
// non-directory dirfd must fail with ENOTDIR. Preserve the raw syscall for both
// instead of translating a synthetic textual path through the virtual view.
static int at_raw_passthrough(int dirfd, const char *path) {
    if (!path || !*path) return 1;
    if (path[0] != '/' && dirfd != AT_FDCWD) {
        struct stat st;
        if (fstat(dirfd, &st) != 0) return 1;
        if (!S_ISDIR(st.st_mode)) return 1;
    }
    return 0;
}

// Wine can address the game through a drive mapping (for example Proton's
// S: Steam library drive) that was created after S2MM_VFS_ALIAS was built.
// Resolve the `.../dosdevices/<letter>:` prefix so new paths still match.
static int resolve_drive_alias(const char *norm, char *out) {
    const char *p = norm;
    while ((p = strstr(p, "/dosdevices/")) != NULL) {
        const char *drive = p + strlen("/dosdevices/");
        int letter = (drive[0] >= 'a' && drive[0] <= 'z') ||
                     (drive[0] >= 'A' && drive[0] <= 'Z');
        if (letter && drive[1] == ':') {
            size_t link_len = (size_t)(drive - norm) + 2;
            if (link_len < PMAX) {
                char link[PMAX];
                memcpy(link, norm, link_len);
                link[link_len] = 0;
                char target[PMAX];
                if (r_realpath && r_realpath(link, target)) {
                    const char *rest = norm + link_len;
                    if (!strcmp(target, "/"))
                        snprintf(out, PMAX, "%s", *rest ? rest : "/");
                    else if (!*rest)
                        snprintf(out, PMAX, "%s", target);
                    else
                        snprintf(out, PMAX, "%s/%s", target, rest[0] == '/' ? rest + 1 : rest);
                    return 1;
                }
            }
        }
        p += strlen("/dosdevices/");
    }
    return 0;
}

// Returns 1 for a path inside the virtual root. `rel` points into `norm`.
// `.s2mm-*` components are shim internals (whiteout markers and temporary
// state) and must never be exposed through the virtual namespace.
static int has_internal_component(const char *rel) {
    const char *p = rel;
    while (*p) {
        const char *s = p;
        while (*p && *p != '/') p++;
        size_t n = (size_t)(p - s);
        if (n >= 6 && !strncasecmp(s, ".s2mm-", 6)) return 1;
        if (*p == '/') p++;
    }
    return 0;
}

// Virtual prefix matching preserves the remaining relative path casing while
// comparing root components case-insensitively.
static int upper_vprefix_match(const char *vrel, const char *prefix,
                               const char **rest) {
    if (!*prefix) {
        *rest = vrel;
        return 1;
    }
    const char *v = vrel;
    const char *p = prefix;
    while (*p) {
        const char *pe = strchr(p, '/');
        size_t plen = pe ? (size_t)(pe - p) : strlen(p);
        const char *ve = strchr(v, '/');
        size_t vlen = ve ? (size_t)(ve - v) : strlen(v);
        if (vlen != plen || strncasecmp(v, p, plen) != 0) return 0;
        if (!pe) {
            *rest = ve ? ve + 1 : v + vlen;
            return 1;
        }
        if (!ve) return 0;
        p = pe + 1;
        v = ve + 1;
    }
    return 0;
}

// True when vrel is a proper component prefix of prefix; *next points at the
// first prefix component below vrel.
static int upper_vrel_ancestor(const char *vrel, const char *prefix,
                               const char **next) {
    if (!*prefix) return 0;
    if (!*vrel) {
        *next = prefix;
        return 1;
    }
    const char *v = vrel;
    const char *p = prefix;
    while (*v) {
        const char *ve = strchr(v, '/');
        size_t vlen = ve ? (size_t)(ve - v) : strlen(v);
        const char *pe = strchr(p, '/');
        if (!pe) return 0;
        size_t plen = (size_t)(pe - p);
        if (vlen != plen || strncasecmp(v, p, vlen) != 0) return 0;
        if (!ve) {
            *next = pe + 1;
            return **next ? 1 : 0;
        }
        v = ve + 1;
        p = pe + 1;
    }
    return 0;
}

static int upper_storage_rel(const char *vrel, char *out, size_t cap) {
    if (!vrel || has_internal_component(vrel)) return 0;
    int best = -1;
    size_t best_len = 0;
    const char *best_rest = NULL;
    int fallback = -1;
    for (int i = 0; i < g_upper_rule_count; i++) {
        const char *virt = g_upper_rules[i].virt;
        if (!*virt) {
            if (fallback < 0) fallback = i;
            continue;
        }
        const char *rest = NULL;
        if (!upper_vprefix_match(vrel, virt, &rest)) continue;
        size_t len = strlen(virt);
        if (best < 0 || len > best_len) {
            best = i;
            best_len = len;
            best_rest = rest;
        }
    }
    int n;
    if (best >= 0) {
        const char *phys = g_upper_rules[best].phys;
        if (best_rest && *best_rest)
            n = snprintf(out, cap, "%s/%s", phys, best_rest);
        else
            n = snprintf(out, cap, "%s", phys);
    } else if (fallback >= 0) {
        const char *phys = g_upper_rules[fallback].phys;
        if (*vrel)
            n = snprintf(out, cap, "%s/%s", phys, vrel);
        else
            n = snprintf(out, cap, "%s", phys);
    } else {
        return 0;
    }
    return n >= 0 && (size_t)n < cap;
}

static int upper_full_path(const char *vrel, char *out, size_t cap) {
    char rel[PMAX];
    if (!upper_storage_rel(vrel, rel, sizeof rel)) return 0;
    int n = snprintf(out, cap, "%s/%s", g_upper, rel);
    return n >= 0 && (size_t)n < cap;
}

// Reverse a storage path relative to Overwrite back to a virtual game-relative
// path. Unknown root folders and internal components are rejected.
static int upper_reverse_rel(const char *storage, char *virt, size_t cap) {
    if (!storage) return 0;
    if (!*storage) {
        if (cap < 1) return 0;
        virt[0] = 0;
        return 1;
    }
    if (has_internal_component(storage)) return 0;
    const char *slash = strchr(storage, '/');
    size_t root_len = slash ? (size_t)(slash - storage) : strlen(storage);
    const char *rest = slash ? slash + 1 : "";
    if (slash && !*rest) return 0;
    const char *p = rest;
    while (*p) {
        const char *q = strchr(p, '/');
        size_t n = q ? (size_t)(q - p) : strlen(p);
        if (n == 0 || (n == 1 && p[0] == '.') ||
            (n == 2 && p[0] == '.' && p[1] == '.'))
            return 0;
        if (!q) break;
        p = q + 1;
    }
    int found = -1;
    for (int i = 0; i < g_upper_rule_count; i++) {
        const char *phys = g_upper_rules[i].phys;
        if (strlen(phys) == root_len && strncasecmp(storage, phys, root_len) == 0) {
            found = i;
            break;
        }
    }
    if (found < 0) return 0;
    const char *virtp = g_upper_rules[found].virt;
    int n;
    if (!*virtp) {
        n = snprintf(virt, cap, "%s", rest);
    } else if (*rest) {
        n = snprintf(virt, cap, "%s/%s", virtp, rest);
    } else {
        n = snprintf(virt, cap, "%s", virtp);
    }
    if (n < 0 || (size_t)n >= cap) return 0;
    if (has_internal_component(virt)) return 0;
    return 1;
}

// For a virtual directory that is an ancestor of a mapped root (for example
// Stalker2/Content/Paks with an upper ~mods folder), returns the physical root
// folder path so the virtual ancestor still exists.
static int upper_ancestor_dir(const char *vrel, char *out, size_t cap) {
    for (int i = 0; i < g_upper_rule_count; i++) {
        const char *virt = g_upper_rules[i].virt;
        if (!*virt) continue;
        const char *next = NULL;
        if (!upper_vrel_ancestor(vrel, virt, &next)) continue;
        char root_path[PMAX];
        int n = snprintf(root_path, sizeof root_path, "%s/%s", g_upper,
                         g_upper_rules[i].phys);
        if (n < 0 || (size_t)n >= sizeof root_path) continue;
        struct stat64 st;
        if (r_stat64 && r_stat64(root_path, &st) == 0 && S_ISDIR(st.st_mode)) {
            if (out) snprintf(out, cap, "%s", root_path);
            return 1;
        }
    }
    return 0;
}

// Match results distinguish paths outside the VFS from paths that matched a
// virtual/backing prefix but were rejected because they name shim internals.
// Rejected paths must fail instead of falling through to raw syscalls.
enum { VFS_NO_MATCH = 0, VFS_MATCH = 1, VFS_REJECTED = -1 };

static int match_virtual_prefix(const char *norm, const char *prefix, int allow_empty,
                                const char **rel) {
    if (!prefix || !*prefix) return VFS_NO_MATCH;
    const char *candidate;
    if (!match_prefix(norm, prefix, &candidate)) return VFS_NO_MATCH;
    if (!allow_empty && !*candidate) return VFS_NO_MATCH;
    if (has_internal_component(candidate)) return VFS_REJECTED;
    *rel = candidate;
    return VFS_MATCH;
}

static int match_backing_prefix(const char *norm, const char *prefix, int allow_empty,
                                const char **rel) {
    if (!prefix || !*prefix) return VFS_NO_MATCH;
    const char *candidate;
    if (!match_prefix(norm, prefix, &candidate)) return VFS_NO_MATCH;
    if (!*candidate) {
        // Direct absolute backing roots stay physical. A backing root reached
        // through a relative/dirfd path maps to the virtual root so parent
        // traversal from a layer/Overwrite directory keeps merged semantics.
        if (!allow_empty) return VFS_NO_MATCH;
        *rel = candidate;
        return VFS_MATCH;
    }
    if (has_internal_component(candidate)) return VFS_REJECTED;
    *rel = candidate;
    return VFS_MATCH;
}

// Returns VFS_MATCH for a path inside the virtual root, VFS_REJECTED for a
// matched path naming shim internals, or VFS_NO_MATCH for a host path outside
// the VFS. `rel` points into `norm`.
// `force_backing` is set for paths derived from a relative path or directory
// descriptor (fchdir/getcwd, openat, ...), where host layer/Overwrite paths
// (including the backing roots themselves) must map back to the virtual
// namespace. Direct absolute paths map every backing file/directory/symlink
// below the roots, but direct backing root paths stay physical.
static int virtual_rel_with(const char *path, char *norm, const char **rel, int force_backing) {
    ensure_init();
    if (!g_enabled || !path || !*path) return VFS_NO_MATCH;
    char abs[PMAX];
    const char *candidate = path;
    int relative = path[0] != '/';
    // Wine enumerates a directory with opendir(".") after fchdir.
    if (relative) {
        if (build_abs(AT_FDCWD, path, abs) != 0) return VFS_NO_MATCH;
        candidate = abs;
    }
    if (!normalize_path(candidate, norm, PMAX)) return VFS_NO_MATCH;
    int m;
    m = match_virtual_prefix(norm, g_root, 1, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        vlog("V %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    m = match_virtual_prefix(norm, g_physical_root, 1, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        vlog("P %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    for (int i = 0; i < g_alias_count; i++) {
        m = match_virtual_prefix(norm, g_aliases[i], 1, rel);
        if (m == VFS_REJECTED) return VFS_REJECTED;
        if (m == VFS_MATCH) {
            vlog("A %s -> %s\n", candidate, *rel);
            return VFS_MATCH;
        }
    }
    char resolved[PMAX];
    if (resolve_drive_alias(norm, resolved)) {
        snprintf(norm, PMAX, "%s", resolved);
        m = match_virtual_prefix(norm, g_root, 1, rel);
        if (m == VFS_REJECTED) return VFS_REJECTED;
        if (m == VFS_MATCH) {
            vlog("D %s -> %s\n", candidate, *rel);
            return VFS_MATCH;
        }
        m = match_virtual_prefix(norm, g_physical_root, 1, rel);
        if (m == VFS_REJECTED) return VFS_REJECTED;
        if (m == VFS_MATCH) {
            vlog("D %s -> %s\n", candidate, *rel);
            return VFS_MATCH;
        }
        for (int i = 0; i < g_alias_count; i++) {
            m = match_virtual_prefix(norm, g_aliases[i], 1, rel);
            if (m == VFS_REJECTED) return VFS_REJECTED;
            if (m == VFS_MATCH) {
                vlog("D %s -> %s\n", candidate, *rel);
                return VFS_MATCH;
            }
        }
    }
    // Directory descriptors opened through the VFS point at host layer or
    // Overwrite paths (base > layer > upper for real directories). Map every
    // backing path back into the virtual namespace so fchdir("."), *at() calls
    // and realpath()/getcwd()-derived paths use the merged view and whiteouts.
    int allow_backing_root = force_backing || relative;
    m = match_backing_prefix(norm, g_layer, allow_backing_root, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        vlog("L %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    m = match_backing_prefix(norm, g_layer_real, allow_backing_root, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        vlog("L %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    m = match_backing_prefix(norm, g_upper, allow_backing_root, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        char vbuf[PMAX];
        if (!upper_reverse_rel(*rel, vbuf, sizeof vbuf)) return VFS_REJECTED;
        snprintf(norm, PMAX, "%s", vbuf);
        *rel = norm;
        vlog("U %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    m = match_backing_prefix(norm, g_upper_real, allow_backing_root, rel);
    if (m == VFS_REJECTED) return VFS_REJECTED;
    if (m == VFS_MATCH) {
        char vbuf[PMAX];
        if (!upper_reverse_rel(*rel, vbuf, sizeof vbuf)) return VFS_REJECTED;
        snprintf(norm, PMAX, "%s", vbuf);
        *rel = norm;
        vlog("U %s -> %s\n", candidate, *rel);
        return VFS_MATCH;
    }
    return VFS_NO_MATCH;
}

static int virtual_rel(const char *path, char *norm, const char **rel) {
    return virtual_rel_with(path, norm, rel, 0);
}

static int has_prefix_n(const char *s, const char *p, size_t n) {
    return strlen(p) == n && strncmp(s, p, n) == 0;
}

static int wo_has(const char *rel) {
    for (struct wnode *w = g_whiteouts; w; w = w->next)
        if (!strcmp(w->rel, rel)) return 1;
    return 0;
}

static void wo_clear(void) {
    struct wnode *w = g_whiteouts;
    while (w) {
        struct wnode *next = w->next;
        free(w->rel);
        free(w);
        w = next;
    }
    g_whiteouts = NULL;
}

static void add_whiteout_node(const char *rel) {
    struct wnode *w = calloc(1, sizeof *w);
    if (!w) return;
    w->rel = strdup(rel);
    w->next = g_whiteouts;
    g_whiteouts = w;
}

static void wo_stamp_now(void) {
    struct stat64 st;
    if (r_lstat64(g_whiteout, &st) == 0) {
        g_wo_stamp = st.st_mtim;
        g_wo_stamp_valid = 1;
    } else {
        memset(&g_wo_stamp, 0, sizeof g_wo_stamp);
        g_wo_stamp_valid = 1;
    }
}

// Other processes (tools, the game itself) may add whiteouts at any time, so
// the marker directory's mtime is the source of truth. Rescanning only happens
// when it changes.
static void refresh_whiteouts(void) {
    struct stat64 st;
    if (r_lstat64(g_whiteout, &st) != 0) {
        pthread_mutex_lock(&g_wo_lock);
        if (g_wo_stamp_valid && g_wo_stamp.tv_sec == 0 && g_wo_stamp.tv_nsec == 0) {
            pthread_mutex_unlock(&g_wo_lock);
            return;
        }
        wo_clear();
        memset(&g_wo_stamp, 0, sizeof g_wo_stamp);
        g_wo_stamp_valid = 1;
        pthread_mutex_unlock(&g_wo_lock);
        return;
    }
    pthread_mutex_lock(&g_wo_lock);
    if (!g_wo_stamp_valid || st.st_mtim.tv_sec != g_wo_stamp.tv_sec ||
        st.st_mtim.tv_nsec != g_wo_stamp.tv_nsec) {
        wo_clear();
        scan_whiteouts();
        g_wo_stamp = st.st_mtim;
        g_wo_stamp_valid = 1;
    }
    pthread_mutex_unlock(&g_wo_lock);
}

// Exact match or any parent directory whiteout.
static int whiteouted(const char *rel) {
    if (!g_enabled) return 0;
    refresh_whiteouts();
    pthread_mutex_lock(&g_wo_lock);
    int hit = 0;
    size_t n = strlen(rel);
    for (size_t i = 1; i <= n && !hit; i++) {
        if (rel[i - 1] == '/' || i == n) {
            for (struct wnode *w = g_whiteouts; w; w = w->next) {
                if (has_prefix_n(rel, w->rel, i)) {
                    hit = 1;
                    break;
                }
            }
        }
    }
    pthread_mutex_unlock(&g_wo_lock);
    return hit;
}

static void add_whiteout(const char *rel) {
    pthread_mutex_lock(&g_wo_lock);
    if (!wo_has(rel)) add_whiteout_node(rel);
    pthread_mutex_unlock(&g_wo_lock);
    char marker[PMAX];
    join_path(marker, g_whiteout, rel);
    char parent[PMAX];
    snprintf(parent, sizeof parent, "%s", marker);
    char *slash = strrchr(parent, '/');
    if (slash) {
        *slash = 0;
        // create parent dirs
        for (char *p = parent + 1; *p; p++) {
            if (*p == '/') {
                *p = 0;
                r_mkdir(parent, 0755);
                *p = '/';
            }
        }
        r_mkdir(parent, 0755);
    }
    if (r_open) {
        int fd = r_open(marker, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (fd >= 0) close(fd);
    }
    r_utimensat(AT_FDCWD, g_whiteout, NULL, 0);
    pthread_mutex_lock(&g_wo_lock);
    wo_stamp_now();
    pthread_mutex_unlock(&g_wo_lock);
}

static void drop_whiteout(const char *rel) {
    pthread_mutex_lock(&g_wo_lock);
    struct wnode **pp = &g_whiteouts;
    while (*pp) {
        if (!strcmp((*pp)->rel, rel)) {
            struct wnode *dead = *pp;
            *pp = dead->next;
            free(dead->rel);
            free(dead);
            break;
        }
        pp = &(*pp)->next;
    }
    pthread_mutex_unlock(&g_wo_lock);
    char marker[PMAX];
    join_path(marker, g_whiteout, rel);
    if (r_unlink) r_unlink(marker);
    r_utimensat(AT_FDCWD, g_whiteout, NULL, 0);
    pthread_mutex_lock(&g_wo_lock);
    wo_stamp_now();
    pthread_mutex_unlock(&g_wo_lock);
}

static int lstat_or_zero(const char *path, struct stat64 *st) {
    if (r_lstat64(path, st) == 0) return 1;
    memset(st, 0, sizeof *st);
    return 0;
}

// Resolves a virtual path for reading. Returns 0 and fills `out` on success.
// On failure sets errno (ENOENT) and returns -1.
static int resolve_read(const char *rel, char *out) {
    if (whiteouted(rel)) {
        errno = ENOENT;
        return -1;
    }
    char up[PMAX], lay[PMAX], base[PMAX];
    if (!upper_full_path(rel, up, sizeof up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    join_path(lay, g_layer, rel);
    join_path(base, g_root, rel);

    struct stat64 su, sl, sb;
    int hu = lstat_or_zero(up, &su);
    if (!hu && upper_ancestor_dir(rel, up, sizeof up)) {
        hu = lstat_or_zero(up, &su);
    }
    int hl = lstat_or_zero(lay, &sl);
    int hb = lstat_or_zero(base, &sb);

    // Directories keep the real directory as their base so that its untouched
    // contents stay visible; readdir merges the other layers separately.
    int dir_u = hu && S_ISDIR(su.st_mode);
    int dir_l = hl && S_ISDIR(sl.st_mode);
    int dir_b = hb && S_ISDIR(sb.st_mode);
    if (dir_b) {
        snprintf(out, PMAX, "%s", base);
        return 0;
    }
    if (dir_l) {
        snprintf(out, PMAX, "%s", lay);
        return 0;
    }
    if (dir_u) {
        snprintf(out, PMAX, "%s", up);
        return 0;
    }
    if (hu) {
        snprintf(out, PMAX, "%s", up);
        return 0;
    }
    if (hl) {
        snprintf(out, PMAX, "%s", lay);
        return 0;
    }
    if (hb) {
        snprintf(out, PMAX, "%s", base);
        return 0;
    }
    // Nonexistent: hand the real path to the kernel for the proper errno.
    snprintf(out, PMAX, "%s", base);
    return 0;
}

static int mkdirs_for(const char *path) {
    char tmp[PMAX];
    snprintf(tmp, sizeof tmp, "%s", path);
    char *slash = strrchr(tmp, '/');
    if (!slash || slash == tmp) return 0;
    *slash = 0;
    for (char *p = tmp + 1; *p; p++) {
        if (*p == '/') {
            *p = 0;
            r_mkdir(tmp, 0755);
            *p = '/';
        }
    }
    r_mkdir(tmp, 0755);
    return 0;
}

static int copy_file_ex(const char *src, const char *dst, int make_parents) {
    struct stat64 st;
    if (r_stat64(src, &st) != 0) return -1;
    int in = r_open(src, O_RDONLY | O_CLOEXEC);
    if (in < 0) return -1;
    if (make_parents) mkdirs_for(dst);
    int out = r_open(dst, O_WRONLY | O_CREAT | O_TRUNC | O_CLOEXEC, st.st_mode & 07777);
    if (out < 0) {
        close(in);
        return -1;
    }
    char buf[65536];
    ssize_t n;
    int rc = 0;
    while ((n = read(in, buf, sizeof buf)) > 0) {
        ssize_t off = 0;
        while (off < n) {
            ssize_t w = write(out, buf + off, (size_t)(n - off));
            if (w <= 0) {
                rc = -1;
                break;
            }
            off += w;
        }
        if (rc) break;
    }
    if (n < 0) rc = -1;
    close(in);
    close(out);
    if (rc == 0) {
        struct timespec ts[2] = {st.st_atim, st.st_mtim};
        r_utimensat(AT_FDCWD, dst, ts, 0);
    }
    return rc;
}

static int copy_file(const char *src, const char *dst) {
    return copy_file_ex(src, dst, 1);
}

static int mkdir_one(const char *rel) {
    char path[PMAX], parent[PMAX];
    if (!upper_full_path(rel, path, sizeof path)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    snprintf(parent, sizeof parent, "%s", path);
    char *slash = strrchr(parent, '/');
    if (slash && slash != parent) {
        *slash = 0;
        mkdirs_for(parent);
        *slash = '/';
    }
    return r_mkdir(path, 0755);
}

// Mutating the virtual root itself must be rejected rather than resolving to
// g_upper (or any backing root) and operating on the store directory.
static int reject_virtual_root(const char *rel) {
    if (rel && *rel) return 0;
    errno = EACCES;
    return 1;
}

// Resolves a virtual path for writing; copies up base-game files.
// `create` is nonzero for O_CREAT/mkdir-like operations.
static int resolve_write(const char *rel, char *out, int create) {
    if (reject_virtual_root(rel)) return -1;
    char up[PMAX], lay[PMAX], base[PMAX];
    if (!upper_full_path(rel, up, sizeof up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    join_path(lay, g_layer, rel);
    join_path(base, g_root, rel);

    int gone = whiteouted(rel);
    struct stat64 st;
    if (lstat_or_zero(up, &st)) {
        snprintf(out, PMAX, "%s", up);
        return 0;
    }
    if (lstat_or_zero(lay, &st)) {
        if (S_ISREG(st.st_mode) && (!gone || create)) {
            // Existing active mod file: write the winning mod source in place.
            // The merged layer hard-links the mod source, so no Overwrite copy
            // is created and every layer sees the same inode. Recreating a
            // whiteouted active mod path via create/rename also updates the
            // winning source instead of leaving a new Overwrite shadow.
            snprintf(out, PMAX, "%s", lay);
            return 0;
        }
        if (!gone) {
            if (S_ISDIR(st.st_mode)) {
                mkdir_one(rel);
            } else {
                copy_file(lay, up);
            }
            snprintf(out, PMAX, "%s", up);
            return 0;
        }
    }
    if (!gone && lstat_or_zero(base, &st)) {
        if (S_ISDIR(st.st_mode)) {
            mkdir_one(rel);
        } else {
            copy_file(base, up);
        }
        snprintf(out, PMAX, "%s", up);
        return 0;
    }
    if (create) {
        mkdirs_for(up);
        snprintf(out, PMAX, "%s", up);
        return 0;
    }
    snprintf(out, PMAX, "%s", up);
    return 0;
}

// Clears a whiteout only after the caller successfully created/modified the
// corresponding Overwrite or mod-layer path, so a failed open never
// resurrects a deletion.
static void clear_resolved_whiteout(const char *resolved) {
    const char *layer_roots[2] = {g_layer, g_layer_real};
    for (int i = 0; i < 2; i++) {
        size_t n = strlen(layer_roots[i]);
        if (!layer_roots[i][0] || strncmp(resolved, layer_roots[i], n) != 0 ||
            resolved[n] != '/')
            continue;
        const char *rel = resolved + n + 1;
        if (*rel) {
            drop_whiteout(rel);
            return;
        }
    }
    const char *upper_roots[2] = {g_upper, g_upper_real};
    for (int i = 0; i < 2; i++) {
        size_t n = strlen(upper_roots[i]);
        if (!upper_roots[i][0] || strncmp(resolved, upper_roots[i], n) != 0 ||
            resolved[n] != '/')
            continue;
        const char *storage = resolved + n + 1;
        char virt[PMAX];
        if (upper_reverse_rel(storage, virt, sizeof virt) && *virt) {
            drop_whiteout(virt);
            return;
        }
    }
}

// True when a create-style write targets an existing active mod-layer file
// whose old name is hidden by a whiteout. The caller is logically creating a
// fresh file, so the source inode is truncated/updated in place.
static int layer_recreate(const char *resolved, int create) {
    if (!create) return 0;
    size_t n = strlen(g_layer);
    if (strncmp(resolved, g_layer, n) != 0 || resolved[n] != '/') return 0;
    const char *rel = resolved + n + 1;
    return *rel && whiteouted(rel);
}

// Clear exclusive-create enforcement for a virtual create that maps onto an
// existing whiteouted layer inode, otherwise the kernel sees the physical
// source and fails with EEXIST. Writable recreates truncate at open time.
static int recreate_open_flags(int flags, int recreate) {
    if (!recreate) return flags;
    flags &= ~O_EXCL;
    if ((flags & O_ACCMODE) != O_RDONLY) flags |= O_TRUNC;
    return flags;
}

// A recreate opened read-only does not truncate at open time; truncate the
// existing source explicitly. On failure close the fd and preserve errno so
// the caller does not clear the whiteout.
static int truncate_recreated_readonly(int fd, const char *resolved, int flags) {
    if ((flags & O_ACCMODE) != O_RDONLY) return 0;
    if (r_truncate(resolved, 0) == 0) return 0;
    int saved = errno;
    close(fd);
    errno = saved;
    return -1;
}

static void strip_stdio_exclusive(const char *mode, char *out, size_t cap) {
    size_t j = 0;
    if (!mode) mode = "";
    for (size_t i = 0; mode[i] && j + 1 < cap; i++) {
        if (mode[i] == 'x') continue;
        out[j++] = mode[i];
    }
    out[j] = 0;
}

// stdio append-style recreate opens without O_TRUNC; truncate explicitly and
// fail the open/reopen without clearing the whiteout if truncation fails.
static int truncate_stdio_recreate(FILE *file, const char *mode) {
    if (!file || !mode || mode[0] == 'w') return 0;
    int fd = fileno(file);
    if (fd < 0) {
        int saved = errno ? errno : EBADF;
        fclose(file);
        errno = saved;
        return -1;
    }
    if (ftruncate(fd, 0) != 0) {
        int saved = errno ? errno : EIO;
        fclose(file);
        errno = saved;
        return -1;
    }
    return 0;
}

static int exists_any(const char *rel) {
    if (whiteouted(rel)) return 0;
    char p[PMAX];
    struct stat64 st;
    if (upper_full_path(rel, p, sizeof p) && r_lstat64(p, &st) == 0) return 1;
    if (upper_ancestor_dir(rel, p, sizeof p)) return 1;
    join_path(p, g_layer, rel);
    if (r_lstat64(p, &st) == 0) return 1;
    join_path(p, g_root, rel);
    if (r_lstat64(p, &st) == 0) return 1;
    return 0;
}

// Exclusive-create guard shared by open/openat and stdio x modes. Runs before
// resolve_write so a failed exclusive create cannot copy up, create parents,
// modify a mod source or clear whiteouts.
static int reject_existing_exclusive(const char *path) {
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int st = virtual_rel(use, norm, &rel);
    if (st < 0) {
        errno = ENOENT;
        return 1;
    }
    if (st == 0) {
        if (use != path) {
            struct stat64 stt;
            if (r_lstat64(use, &stt) == 0) {
                errno = EEXIST;
                return 1;
            }
        }
        return 0;
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    if (!exists_any(relbuf)) return 0;
    errno = EEXIST;
    return 1;
}

// ---------------------------------------------------------------------------
// merged directory streams
// ---------------------------------------------------------------------------

struct ventry {
    char name[NAME_MAX + 1];
    unsigned char type;
};

struct vdir {
    DIR *dir;
    char rel[PMAX];
    struct ventry *entries;
    size_t count;
    size_t index;
    int built;
    struct dirent de;
    struct dirent64 de64;
    struct vdir *next;
};

static struct vdir *g_vdirs;
static pthread_mutex_t g_vdir_lock = PTHREAD_MUTEX_INITIALIZER;

static struct vdir *vdir_find(DIR *dir) {
    for (struct vdir *v = g_vdirs; v; v = v->next)
        if (v->dir == dir) return v;
    return NULL;
}

static unsigned char type_of(const char *path) {
    struct stat64 st;
    if (r_lstat64(path, &st) != 0) return DT_UNKNOWN;
    if (S_ISDIR(st.st_mode)) return DT_DIR;
    if (S_ISREG(st.st_mode)) return DT_REG;
    if (S_ISLNK(st.st_mode)) return DT_LNK;
    return DT_UNKNOWN;
}

struct names {
    struct ventry *v;
    size_t n, cap;
};

static int names_seen(struct names *ns, const char *name) {
    for (size_t i = 0; i < ns->n; i++)
        if (!strcasecmp(ns->v[i].name, name)) return 1;
    return 0;
}

static int names_add(struct names *ns, const char *name, unsigned char type) {
    if (names_seen(ns, name)) return 0;
    if (ns->n == ns->cap) {
        size_t cap = ns->cap ? ns->cap * 2 : 64;
        struct ventry *v = realloc(ns->v, cap * sizeof *v);
        if (!v) return -1;
        ns->v = v;
        ns->cap = cap;
    }
    snprintf(ns->v[ns->n].name, sizeof ns->v[0].name, "%s", name);
    ns->v[ns->n].type = type;
    ns->n++;
    return 0;
}

static void names_scan_dir(struct names *ns, const char *path, const char *rel, int layered) {
    DIR *d = r_opendir(path);
    if (!d) return;
    struct scan_entry e;
    while (scan_next(d, &e)) {
        if (!strcmp(e.name, ".") || !strcmp(e.name, "..")) continue;
        if (!strncasecmp(e.name, ".s2mm-", 6)) continue;
        char child[PMAX];
        if (rel && *rel)
            snprintf(child, sizeof child, "%s/%s", rel, e.name);
        else
            snprintf(child, sizeof child, "%s", e.name);
        if (layered && whiteouted(child)) continue;
        if (names_seen(ns, e.name)) continue;
        unsigned char t = e.type;
        char full[PMAX];
        snprintf(full, sizeof full, "%s/%s", path, e.name);
        if (t == DT_UNKNOWN) t = type_of(full);
        names_add(ns, e.name, t);
    }
    r_closedir(d);
}

static void vdir_scan_upper(struct names *ns, const char *vrel) {
    char p[PMAX];
    if (upper_full_path(vrel, p, sizeof p))
        names_scan_dir(ns, p, vrel, 1);
    // Surface virtual ancestors of mapped root folders even when only the
    // deeper physical root folder exists in Overwrite.
    for (int i = 0; i < g_upper_rule_count; i++) {
        const char *virt = g_upper_rules[i].virt;
        if (!*virt) continue;
        const char *next = NULL;
        if (!upper_vrel_ancestor(vrel, virt, &next)) continue;
        const char *slash = strchr(next, '/');
        size_t nlen = slash ? (size_t)(slash - next) : strlen(next);
        if (nlen == 0 || nlen > NAME_MAX) continue;
        char root_path[PMAX];
        int rp = snprintf(root_path, sizeof root_path, "%s/%s", g_upper,
                          g_upper_rules[i].phys);
        if (rp < 0 || (size_t)rp >= sizeof root_path) continue;
        struct stat64 st;
        if (!r_stat64 || r_stat64(root_path, &st) != 0 ||
            !S_ISDIR(st.st_mode))
            continue;
        char name[NAME_MAX + 1];
        memcpy(name, next, nlen);
        name[nlen] = 0;
        char child[PMAX];
        int cn = *vrel ? snprintf(child, sizeof child, "%s/%s", vrel, name)
                       : snprintf(child, sizeof child, "%s", name);
        if (cn < 0 || (size_t)cn >= sizeof child) continue;
        if (whiteouted(child)) continue;
        names_add(ns, name, DT_DIR);
    }
}

static void vdir_build(struct vdir *v) {
    struct names ns = {0};
    names_add(&ns, ".", DT_DIR);
    names_add(&ns, "..", DT_DIR);

    // Highest priority first: upper, layer, real. Type lookups follow the
    // same precedence because names_seen keeps the first occurrence.
    char p[PMAX];
    vdir_scan_upper(&ns, v->rel);
    join_path(p, g_layer, v->rel);
    names_scan_dir(&ns, p, v->rel, 1);
    join_path(p, g_root, v->rel);
    names_scan_dir(&ns, p, v->rel, 1);

    v->entries = ns.v;
    v->count = ns.n;
    v->built = 1;

}

static struct vdir *vdir_new(DIR *dir, const char *rel) {
    struct vdir *v = calloc(1, sizeof *v);
    if (!v) return NULL;
    v->dir = dir;
    snprintf(v->rel, sizeof v->rel, "%s", rel);
    pthread_mutex_lock(&g_vdir_lock);
    v->next = g_vdirs;
    g_vdirs = v;
    pthread_mutex_unlock(&g_vdir_lock);
    return v;
}

static void vdir_remove(DIR *dir) {
    pthread_mutex_lock(&g_vdir_lock);
    struct vdir **pp = &g_vdirs;
    while (*pp) {
        if ((*pp)->dir == dir) {
            struct vdir *dead = *pp;
            *pp = dead->next;
            free(dead->entries);
            free(dead);
            break;
        }
        pp = &(*pp)->next;
    }
    pthread_mutex_unlock(&g_vdir_lock);
}

static int vdir_child_name(struct vdir *v, struct dirent *de, const char *name,
                           unsigned char type, ino64_t ino) {
    if ((ino64_t)(ino_t)ino != ino) {
        errno = EOVERFLOW;
        return -1;
    }
    memset(de, 0, sizeof *de);
    de->d_ino = (ino_t)ino;
    de->d_off = (off_t)v->index;
    de->d_reclen = sizeof *de;
    de->d_type = type;
    snprintf(de->d_name, sizeof de->d_name, "%s", name);
    return 0;
}

static void vdir_child_name64(struct vdir *v, struct dirent64 *de, const char *name,
                              unsigned char type, ino64_t ino) {
    memset(de, 0, sizeof *de);
    de->d_ino = ino;
    de->d_off = (__off64_t)v->index;
    de->d_reclen = (unsigned short)sizeof *de;
    de->d_type = type;
    snprintf(de->d_name, sizeof de->d_name, "%s", name);
}

static ino64_t vdir_entry_ino(const struct vdir *v, const struct ventry *e) {
    if (!strcmp(e->name, ".") || !strcmp(e->name, "..")) return 0;
    struct stat64 st;
    char child[PMAX];
    int cn = *v->rel ? snprintf(child, sizeof child, "%s/%s", v->rel, e->name)
                     : snprintf(child, sizeof child, "%s", e->name);
    if (cn < 0 || (size_t)cn >= sizeof child) return 0;
    char full[PMAX];
    if (e->type == DT_DIR) {
        // Match resolve_read directory precedence: base, layer, upper, then
        // the synthetic root-ancestor fallback.
        join_path(full, g_root, child);
        if (r_lstat64(full, &st) == 0 && S_ISDIR(st.st_mode))
            return (ino64_t)st.st_ino;
        join_path(full, g_layer, child);
        if (r_lstat64(full, &st) == 0 && S_ISDIR(st.st_mode))
            return (ino64_t)st.st_ino;
        if (upper_full_path(child, full, sizeof full) &&
            r_lstat64(full, &st) == 0 && S_ISDIR(st.st_mode))
            return (ino64_t)st.st_ino;
        if (upper_ancestor_dir(child, full, sizeof full) &&
            r_lstat64(full, &st) == 0 && S_ISDIR(st.st_mode))
            return (ino64_t)st.st_ino;
    }
    if (upper_full_path(child, full, sizeof full) && r_lstat64(full, &st) == 0)
        return (ino64_t)st.st_ino;
    join_path(full, g_layer, child);
    if (r_lstat64(full, &st) == 0) return (ino64_t)st.st_ino;
    join_path(full, g_root, child);
    if (r_lstat64(full, &st) == 0) return (ino64_t)st.st_ino;
    if (upper_ancestor_dir(child, full, sizeof full) &&
        r_lstat64(full, &st) == 0)
        return (ino64_t)st.st_ino;
    return 0;
}

// ---------------------------------------------------------------------------
// hooks
// ---------------------------------------------------------------------------

static int is_write_flags(int flags) {
    return (flags & O_ACCMODE) != O_RDONLY || (flags & (O_CREAT | O_TRUNC | O_APPEND));
}

static int resolve_call_path(const char *path, char *resolved, int write, int create) {
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int st = virtual_rel(use, norm, &rel);
    if (st < 0) {
        errno = ENOENT;
        return -1;
    }
    if (st == 0) {
        snprintf(resolved, PMAX, "%s", use);
        return 0;
    }
    // `rel` points into norm; resolve_read/write copy what they need, but
    // whiteout lookups need a stable pointer.
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    if (write)
        return resolve_write(relbuf, resolved, create);
    return resolve_read(relbuf, resolved);
}

int open(const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    ensure_init();
    if (!g_enabled) return r_open(path, flags, mode);
    int write = is_write_flags(flags);
    int create = (flags & O_CREAT) != 0;
    if (create && (flags & O_EXCL) && reject_existing_exclusive(path)) return -1;
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, write, create) != 0) return -1;
    int recreate = write && layer_recreate(resolved, create);
    flags = recreate_open_flags(flags, recreate);
    vlog("open %s -> %s (%d)\n", path, resolved, flags);
    int fd = r_open(resolved, flags, mode);
    if (fd >= 0 && recreate && truncate_recreated_readonly(fd, resolved, flags) != 0)
        return -1;
    if (fd >= 0 && write) clear_resolved_whiteout(resolved);
    return fd;
}

int open64(const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    return open(path, flags, mode);
}

static int mode_is_write(const char *mode) {
    if (!mode || !*mode) return 0;
    return mode[0] == 'w' || mode[0] == 'a' || strchr(mode, '+') != NULL;
}

static int mode_creates(const char *mode) {
    return mode && (mode[0] == 'w' || mode[0] == 'a');
}

FILE *fopen(const char *path, const char *mode) {
    ensure_init();
    if (!g_enabled || !r_fopen) return r_fopen(path, mode);
    int write = mode_is_write(mode);
    int create = mode_creates(mode);
    if (create && mode && strchr(mode, 'x') && reject_existing_exclusive(path)) return NULL;
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, write, create) != 0) return NULL;
    int recreate = write && layer_recreate(resolved, create);
    char modebuf[32];
    const char *use_mode = mode;
    if (recreate) {
        strip_stdio_exclusive(mode, modebuf, sizeof modebuf);
        use_mode = modebuf;
    }
    vlog("fopen %s -> %s (%s)\n", path, resolved, use_mode ? use_mode : "");
    FILE *file = r_fopen(resolved, use_mode);
    if (file && recreate && truncate_stdio_recreate(file, use_mode) != 0) return NULL;
    if (file && write) clear_resolved_whiteout(resolved);
    return file;
}

FILE *fopen64(const char *path, const char *mode) { return fopen(path, mode); }

FILE *freopen(const char *path, const char *mode, FILE *stream) {
    ensure_init();
    if (!g_enabled || !r_freopen || !path) return r_freopen(path, mode, stream);
    int write = mode_is_write(mode);
    int create = mode_creates(mode);
    if (create && mode && strchr(mode, 'x') && reject_existing_exclusive(path)) return NULL;
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, write, create) != 0) return NULL;
    int recreate = write && layer_recreate(resolved, create);
    char modebuf[32];
    const char *use_mode = mode;
    if (recreate) {
        strip_stdio_exclusive(mode, modebuf, sizeof modebuf);
        use_mode = modebuf;
    }
    vlog("freopen %s -> %s (%s)\n", path, resolved, use_mode ? use_mode : "");
    FILE *file = r_freopen(resolved, use_mode, stream);
    if (file && recreate && truncate_stdio_recreate(file, use_mode) != 0) return NULL;
    if (file && write) clear_resolved_whiteout(resolved);
    return file;
}

FILE *freopen64(const char *path, const char *mode, FILE *stream) {
    return freopen(path, mode, stream);
}

int creat(const char *path, mode_t mode) {
    return open(path, O_WRONLY | O_CREAT | O_TRUNC, mode);
}

int creat64(const char *path, mode_t mode) { return creat(path, mode); }

int openat(int dirfd, const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_openat(dirfd, path, flags, mode);
    int write = is_write_flags(flags);
    int create = (flags & O_CREAT) != 0;
    int exclusive = create && (flags & O_EXCL) != 0;
    if (path[0] == '/') {
        if (exclusive && reject_existing_exclusive(path)) return -1;
        char resolved[PMAX];
        if (resolve_call_path(path, resolved, write, create) != 0) return -1;
        int recreate = write && layer_recreate(resolved, create);
        flags = recreate_open_flags(flags, recreate);
        vlog("openat %s -> %s (%d)\n", path, resolved, flags);
        int fd = r_openat(AT_FDCWD, resolved, flags, mode);
        if (fd >= 0 && recreate && truncate_recreated_readonly(fd, resolved, flags) != 0)
            return -1;
        if (fd >= 0 && write) clear_resolved_whiteout(resolved);
        return fd;
    }
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_openat(dirfd, path, flags, mode);
    if (exclusive && reject_existing_exclusive(abs)) return -1;
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_openat(AT_FDCWD, use, flags, mode);
        return r_openat(dirfd, path, flags, mode);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    if (exclusive && exists_any(relbuf)) {
        errno = EEXIST;
        return -1;
    }
    char resolved[PMAX];
    int rrc = write ? resolve_write(relbuf, resolved, create)
                    : resolve_read(relbuf, resolved);
    if (rrc != 0) return -1;
    int recreate = write && layer_recreate(resolved, create);
    flags = recreate_open_flags(flags, recreate);
    vlog("openat %s -> %s (%d)\n", path, resolved, flags);
    int fd = r_openat(AT_FDCWD, resolved, flags, mode);
    if (fd >= 0 && recreate && truncate_recreated_readonly(fd, resolved, flags) != 0)
        return -1;
    if (fd >= 0 && write) clear_resolved_whiteout(resolved);
    return fd;
}

int openat64(int dirfd, const char *path, int flags, ...) {
    mode_t mode = 0;
    if (flags & O_CREAT) {
        va_list ap;
        va_start(ap, flags);
        mode = (mode_t)va_arg(ap, int);
        va_end(ap);
    }
    return openat(dirfd, path, flags, mode);
}

static int stat_common(const char *path, struct stat *st, int follow) {
    ensure_init();
    if (!g_enabled) return follow ? r_stat(path, st) : r_lstat(path, st);
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, 0, 0) != 0) return -1;
    return follow ? r_stat(resolved, st) : r_lstat(resolved, st);
}

static int stat64_common(const char *path, struct stat64 *st, int follow) {
    ensure_init();
    if (!g_enabled) return follow ? r_stat64(path, st) : r_lstat64(path, st);
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, 0, 0) != 0) return -1;
    return follow ? r_stat64(resolved, st) : r_lstat64(resolved, st);
}

int stat(const char *path, struct stat *st) { return stat_common(path, st, 1); }
int stat64(const char *path, struct stat64 *st) { return stat64_common(path, st, 1); }
int lstat(const char *path, struct stat *st) { return stat_common(path, st, 0); }
int lstat64(const char *path, struct stat64 *st) { return stat64_common(path, st, 0); }

static int fstatat_common(int dirfd, const char *path, struct stat *st, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_fstatat(dirfd, path, st, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_fstatat(dirfd, path, st, flags);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_fstatat(AT_FDCWD, use, st, flags);
        return r_fstatat(dirfd, path, st, flags);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return -1;
    return r_fstatat(AT_FDCWD, resolved, st, flags);
}

int fstatat(int dirfd, const char *path, struct stat *st, int flags) {
    return fstatat_common(dirfd, path, st, flags);
}

int statx(int dirfd, const char *path, int flags, unsigned int mask, struct statx *st) {
    ensure_init();
    if (!g_enabled || !path || !r_statx || at_raw_passthrough(dirfd, path))
        return r_statx(dirfd, path, flags, mask, st);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0)
        return r_statx(dirfd, path, flags, mask, st);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_statx(AT_FDCWD, use, flags, mask, st);
        return r_statx(dirfd, path, flags, mask, st);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return -1;
    return r_statx(AT_FDCWD, resolved, flags, mask, st);
}
static int fstatat64_common(int dirfd, const char *path, struct stat64 *st, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_fstatat64(dirfd, path, st, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_fstatat64(dirfd, path, st, flags);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_fstatat64(AT_FDCWD, use, st, flags);
        return r_fstatat64(dirfd, path, st, flags);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return -1;
    return r_fstatat64(AT_FDCWD, resolved, st, flags);
}

int fstatat64(int dirfd, const char *path, struct stat64 *st, int flags) {
    return fstatat64_common(dirfd, path, st, flags);
}

int access(const char *path, int mode) {
    ensure_init();
    if (!g_enabled) return r_access(path, mode);
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, 0, 0) != 0) return -1;
    return r_access(resolved, mode);
}

int faccessat(int dirfd, const char *path, int mode, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_faccessat(dirfd, path, mode, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_faccessat(dirfd, path, mode, flags);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_faccessat(AT_FDCWD, use, mode, flags);
        return r_faccessat(dirfd, path, mode, flags);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return -1;
    return r_faccessat(AT_FDCWD, resolved, mode, flags);
}

int eaccess(const char *path, int mode) { return access(path, mode); }
int euidaccess(const char *path, int mode) { return access(path, mode); }

DIR *opendir(const char *path) {
    ensure_init();
    if (!g_enabled) return r_opendir(path);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return NULL;
    }
    if (vst == 0) return r_opendir(use);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    if (whiteouted(relbuf)) {
        errno = ENOENT;
        return NULL;
    }
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return NULL;
    DIR *d = r_opendir(resolved);
    if (!d) return NULL;
    vdir_new(d, relbuf);
    return d;
}

DIR *opendir64(const char *path) { return opendir(path); }

DIR *fdopendir(int fd) {
    ensure_init();
    if (!g_enabled) return r_fdopendir(fd);
    char p[PMAX];
    if (fd_path(fd, p) != 0) return r_fdopendir(fd);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(p, norm, &rel, 1);
    if (vst < 0) {
        errno = ENOENT;
        return NULL;
    }
    if (vst == 0) return r_fdopendir(fd);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    DIR *d = r_fdopendir(fd);
    if (!d) return NULL;
    vdir_new(d, relbuf);
    return d;
}

struct dirent *readdir(DIR *dir) {
    ensure_init();
    if (!g_enabled) return r_readdir(dir);
    pthread_mutex_lock(&g_vdir_lock);
    struct vdir *v = vdir_find(dir);
    if (!v) {
        pthread_mutex_unlock(&g_vdir_lock);
        return r_readdir(dir);
    }
    if (!v->built) vdir_build(v);
    if (v->index >= v->count) {
        pthread_mutex_unlock(&g_vdir_lock);
        return NULL;
    }
    struct ventry *e = &v->entries[v->index];
    ino64_t ino = vdir_entry_ino(v, e);
    if (vdir_child_name(v, &v->de, e->name, e->type, ino) != 0) {
        pthread_mutex_unlock(&g_vdir_lock);
        return NULL;
    }
    v->index++;
    pthread_mutex_unlock(&g_vdir_lock);
    return &v->de;
}

struct dirent64 *readdir64(DIR *dir) {
    ensure_init();
    if (!g_enabled) return r_readdir64(dir);
    pthread_mutex_lock(&g_vdir_lock);
    struct vdir *v = vdir_find(dir);
    if (!v) {
        pthread_mutex_unlock(&g_vdir_lock);
        return r_readdir64(dir);
    }
    if (!v->built) vdir_build(v);
    if (v->index >= v->count) {
        pthread_mutex_unlock(&g_vdir_lock);
        return NULL;
    }
    struct ventry *e = &v->entries[v->index];
    ino64_t ino = vdir_entry_ino(v, e);
    v->index++;
    vdir_child_name64(v, &v->de64, e->name, e->type, ino);
    pthread_mutex_unlock(&g_vdir_lock);
    return &v->de64;
}

int closedir(DIR *dir) {
    ensure_init();
    if (g_enabled) vdir_remove(dir);
    return r_closedir(dir);
}

void rewinddir(DIR *dir) {
    ensure_init();
    if (g_enabled) {
        pthread_mutex_lock(&g_vdir_lock);
        struct vdir *v = vdir_find(dir);
        if (v) {
            free(v->entries);
            v->entries = NULL;
            v->count = 0;
            v->index = 0;
            v->built = 0;
        }
        pthread_mutex_unlock(&g_vdir_lock);
    }
    r_rewinddir(dir);
}

long telldir(DIR *dir) {
    ensure_init();
    if (g_enabled) {
        pthread_mutex_lock(&g_vdir_lock);
        struct vdir *v = vdir_find(dir);
        long pos = v ? (long)v->index : -1;
        pthread_mutex_unlock(&g_vdir_lock);
        if (pos >= 0) return pos;
    }
    return r_telldir(dir);
}

void seekdir(DIR *dir, long pos) {
    ensure_init();
    if (g_enabled) {
        pthread_mutex_lock(&g_vdir_lock);
        struct vdir *v = vdir_find(dir);
        if (v) {
            if (!v->built) vdir_build(v);
            v->index = (pos < 0) ? 0 : (size_t)pos;
            pthread_mutex_unlock(&g_vdir_lock);
            return;
        }
        pthread_mutex_unlock(&g_vdir_lock);
    }
    r_seekdir(dir, pos);
}

static int mkdir_rel(const char *rel, mode_t mode) {
    if (reject_virtual_root(rel)) return -1;
    if (exists_any(rel)) {
        errno = EEXIST;
        return -1;
    }
    char up[PMAX];
    if (!upper_full_path(rel, up, sizeof up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    mkdirs_for(up);
    int rc = r_mkdir(up, mode);
    if (rc == 0) clear_resolved_whiteout(up);
    return rc;
}

int mkdir(const char *path, mode_t mode) {
    ensure_init();
    if (!g_enabled) return r_mkdir(path, mode);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_mkdir(use, mode);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return mkdir_rel(relbuf, mode);
}

int mkdirat(int dirfd, const char *path, mode_t mode) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_mkdirat(dirfd, path, mode);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_mkdirat(dirfd, path, mode);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_mkdir(use, mode);
        return r_mkdirat(dirfd, path, mode);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return mkdir_rel(relbuf, mode);
}

static int path_under(const char *path, const char *prefix) {
    size_t n = strlen(prefix);
    if (strncmp(path, prefix, n) != 0) return 0;
    return path[n] == '/' || path[n] == 0;
}

static int same_file(const char *a, const char *b) {
    struct stat64 sa, sb;
    if (r_stat64(a, &sa) != 0 || r_stat64(b, &sb) != 0) return 0;
    return sa.st_dev == sb.st_dev && sa.st_ino == sb.st_ino;
}

static int unlink_common(const char *rel, int is_dir) {
    if (reject_virtual_root(rel)) return -1;
    char up[PMAX];
    if (!upper_full_path(rel, up, sizeof up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    struct stat64 st;
    int has_upper = r_lstat64(up, &st) == 0;
    if (has_upper) {
        int rc = is_dir ? r_rmdir(up) : r_unlink(up);
        if (rc != 0) return rc;
    }
    // Hide anything still provided by the mod layer or the real game folder.
    if (exists_any(rel)) {
        add_whiteout(rel);
        return 0;
    }
    if (has_upper) return 0;
    errno = ENOENT;
    return -1;
}

int unlink(const char *path) {
    ensure_init();
    if (!g_enabled) return r_unlink(path);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_unlink(use);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return unlink_common(relbuf, 0);
}

int unlinkat(int dirfd, const char *path, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_unlinkat(dirfd, path, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_unlinkat(dirfd, path, flags);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_unlinkat(AT_FDCWD, use, flags);
        return r_unlinkat(dirfd, path, flags);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return unlink_common(relbuf, (flags & AT_REMOVEDIR) != 0);
}

int rmdir(const char *path) {
    ensure_init();
    if (!g_enabled) return r_rmdir(path);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_rmdir(use);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return unlink_common(relbuf, 1);
}

static int rename_internal(const char *src, const char *dst) {
    // src/dst are virtual relative paths.
    if (reject_virtual_root(src) || reject_virtual_root(dst)) return -1;
    char up_dst[PMAX];
    if (resolve_write(dst, up_dst, 1) != 0) return -1;
    char up_src[PMAX];
    if (!upper_full_path(src, up_src, sizeof up_src)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    struct stat64 st;
    if (r_lstat64(up_src, &st) == 0) {
        if (same_file(up_src, up_dst)) return 0;
        int rc;
        if (path_under(up_dst, g_layer)) {
            // Destination is an active mod file: replace its contents in place
            // so the winning mod source inode is updated. The temp Overwrite
            // source is removed after the copy instead of replacing the layer
            // directory entry with an orphan hardlink. The layer destination
            // already exists, so do not create parent directories there.
            rc = copy_file_ex(up_src, up_dst, 0);
            if (rc == 0 && r_unlink(up_src) != 0) rc = -1;
            if (rc == 0) {
                clear_resolved_whiteout(up_dst);
                if (exists_any(src)) add_whiteout(src);
            }
            return rc;
        }
        rc = r_rename(up_src, up_dst);
        if (rc == 0) {
            clear_resolved_whiteout(up_dst);
            if (exists_any(src)) add_whiteout(src);
        }
        return rc;
    }
    char resolved[PMAX];
    if (resolve_read(src, resolved) != 0) return -1;
    if (r_stat64(resolved, &st) != 0) return -1;
    if (S_ISDIR(st.st_mode)) {
        // Shallow recursive copy for directory renames.
        char cmd[PMAX * 2];
        (void)cmd;
        mkdirs_for(up_dst);
        r_mkdir(up_dst, st.st_mode & 07777);
        DIR *d = r_opendir(resolved);
        if (d) {
            struct scan_entry e;
            while (scan_next(d, &e)) {
                if (!strcmp(e.name, ".") || !strcmp(e.name, "..")) continue;
                char cs[PMAX], cd[PMAX];
                snprintf(cs, sizeof cs, "%s/%s", src, e.name);
                snprintf(cd, sizeof cd, "%s/%s", dst, e.name);
                rename_internal(cs, cd);
            }
            r_closedir(d);
        }
        clear_resolved_whiteout(up_dst);
        add_whiteout(src);
        return 0;
    }
    if (same_file(resolved, up_dst)) return 0;
    // Layer destinations already exist in the merged farm; only create
    // parents for Overwrite destinations.
    if (copy_file_ex(resolved, up_dst, !path_under(up_dst, g_layer)) != 0) return -1;
    clear_resolved_whiteout(up_dst);
    add_whiteout(src);
    return 0;
}

int rename(const char *src, const char *dst) {
    ensure_init();
    if (!g_enabled) return r_rename(src, dst);
    char sbuf[PMAX], dbuf[PMAX];
    const char *ps = redirect_or(src, sbuf);
    const char *pd = redirect_or(dst, dbuf);
    char n1[PMAX], n2[PMAX];
    const char *r1 = NULL, *r2 = NULL;
    int v1 = virtual_rel(ps, n1, &r1);
    int v2 = virtual_rel(pd, n2, &r2);
    if (v1 < 0 || v2 < 0) {
        errno = ENOENT;
        return -1;
    }
    if (!v1 && !v2) return r_rename(ps, pd);
    if (!v1 || !v2) {
        errno = EXDEV;
        return -1;
    }
    char a[PMAX], b[PMAX];
    snprintf(a, sizeof a, "%s", r1);
    snprintf(b, sizeof b, "%s", r2);
    return rename_internal(a, b);
}

int renameat(int olddir, const char *src, int newdir, const char *dst) {
    ensure_init();
    if (!g_enabled || !src || !dst ||
        at_raw_passthrough(olddir, src) || at_raw_passthrough(newdir, dst))
        return r_renameat(olddir, src, newdir, dst);
    char a[PMAX], b[PMAX];
    if (build_abs(olddir, src, a) != 0 || build_abs(newdir, dst, b) != 0)
        return r_renameat(olddir, src, newdir, dst);
    char arb[PMAX], brb[PMAX];
    int red_a = redirect_host_path(a, arb);
    int red_b = redirect_host_path(b, brb);
    const char *ua = red_a ? arb : a;
    const char *ub = red_b ? brb : b;
    char n1[PMAX], n2[PMAX];
    const char *r1 = NULL, *r2 = NULL;
    int v1 = virtual_rel_with(ua, n1, &r1, !red_a && src[0] != '/');
    int v2 = virtual_rel_with(ub, n2, &r2, !red_b && dst[0] != '/');
    if (v1 < 0 || v2 < 0) {
        errno = ENOENT;
        return -1;
    }
    if (!v1 && !v2) {
        if (red_a || red_b) return r_rename(ua, ub);
        return r_renameat(olddir, src, newdir, dst);
    }
    if (!v1 || !v2) {
        errno = EXDEV;
        return -1;
    }
    char ra[PMAX], rb[PMAX];
    snprintf(ra, sizeof ra, "%s", r1);
    snprintf(rb, sizeof rb, "%s", r2);
    return rename_internal(ra, rb);
}

int renameat2(int olddir, const char *src, int newdir, const char *dst, unsigned int flags) {
    if (flags != 0) {
        errno = EINVAL;
        return -1;
    }
    return renameat(olddir, src, newdir, dst);
}

static int link_rel(const char *a, const char *b) {
    if (reject_virtual_root(a) || reject_virtual_root(b)) return -1;
    char src_path[PMAX], dst_up[PMAX];
    if (resolve_write(a, src_path, 0) != 0) return -1;
    if (!path_under(src_path, g_upper)) {
        char copy[PMAX];
        if (!upper_full_path(a, copy, sizeof copy)) {
            errno = ENAMETOOLONG;
            return -1;
        }
        if (copy_file(src_path, copy) != 0) return -1;
        snprintf(src_path, sizeof src_path, "%s", copy);
    }
    if (!upper_full_path(b, dst_up, sizeof dst_up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    mkdirs_for(dst_up);
    int rc = r_link(src_path, dst_up);
    if (rc == 0) clear_resolved_whiteout(dst_up);
    return rc;
}

int link(const char *src, const char *dst) {
    ensure_init();
    if (!g_enabled) return r_link(src, dst);
    char sbuf[PMAX], dbuf[PMAX];
    const char *ps = redirect_or(src, sbuf);
    const char *pd = redirect_or(dst, dbuf);
    char n1[PMAX], n2[PMAX];
    const char *r1 = NULL, *r2 = NULL;
    int v1 = virtual_rel(ps, n1, &r1);
    int v2 = virtual_rel(pd, n2, &r2);
    if (v1 < 0 || v2 < 0) {
        errno = ENOENT;
        return -1;
    }
    if (!v1 && !v2) return r_link(ps, pd);
    if (!v1 || !v2) {
        errno = EXDEV;
        return -1;
    }
    char a[PMAX], b[PMAX];
    snprintf(a, sizeof a, "%s", r1);
    snprintf(b, sizeof b, "%s", r2);
    return link_rel(a, b);
}

int linkat(int olddir, const char *src, int newdir, const char *dst, int flags) {
    ensure_init();
    if (!g_enabled || !src || !dst ||
        at_raw_passthrough(olddir, src) || at_raw_passthrough(newdir, dst))
        return r_linkat(olddir, src, newdir, dst, flags);
    char a[PMAX], b[PMAX];
    if (build_abs(olddir, src, a) != 0 || build_abs(newdir, dst, b) != 0)
        return r_linkat(olddir, src, newdir, dst, flags);
    char arb[PMAX], brb[PMAX];
    int red_a = redirect_host_path(a, arb);
    int red_b = redirect_host_path(b, brb);
    const char *ua = red_a ? arb : a;
    const char *ub = red_b ? brb : b;
    char n1[PMAX], n2[PMAX];
    const char *r1 = NULL, *r2 = NULL;
    int v1 = virtual_rel_with(ua, n1, &r1, !red_a && src[0] != '/');
    int v2 = virtual_rel_with(ub, n2, &r2, !red_b && dst[0] != '/');
    if (v1 < 0 || v2 < 0) {
        errno = ENOENT;
        return -1;
    }
    if (!v1 && !v2) {
        if (red_a || red_b) return r_link(ua, ub);
        return r_linkat(olddir, src, newdir, dst, flags);
    }
    if (!v1 || !v2) {
        errno = EXDEV;
        return -1;
    }
    char ra[PMAX], rb[PMAX];
    snprintf(ra, sizeof ra, "%s", r1);
    snprintf(rb, sizeof rb, "%s", r2);
    return link_rel(ra, rb);
}

static int symlink_rel(const char *target, const char *rel) {
    if (reject_virtual_root(rel)) return -1;
    char up[PMAX];
    if (!upper_full_path(rel, up, sizeof up)) {
        errno = ENAMETOOLONG;
        return -1;
    }
    mkdirs_for(up);
    int rc = r_symlink(target, up);
    if (rc == 0) clear_resolved_whiteout(up);
    return rc;
}

int symlink(const char *target, const char *path) {
    ensure_init();
    if (!g_enabled) return r_symlink(target, path);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_symlink(target, use);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return symlink_rel(target, relbuf);
}

int symlinkat(const char *target, int dirfd, const char *path) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_symlinkat(target, dirfd, path);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_symlinkat(target, dirfd, path);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_symlink(target, use);
        return r_symlinkat(target, dirfd, path);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return symlink_rel(target, relbuf);
}

ssize_t readlink(const char *path, char *buf, size_t size) {
    ensure_init();
    if (!g_enabled) return r_readlink(path, buf, size);
    char resolved[PMAX];
    if (resolve_call_path(path, resolved, 0, 0) != 0) return -1;
    return r_readlink(resolved, buf, size);
}

ssize_t readlinkat(int dirfd, const char *path, char *buf, size_t size) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_readlinkat(dirfd, path, buf, size);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_readlinkat(dirfd, path, buf, size);
    char rdir[PMAX];
    int redirected = redirect_host_path(abs, rdir);
    const char *use = redirected ? rdir : abs;
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel_with(use, norm, &rel, !redirected && path[0] != '/');
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) {
        if (redirected) return r_readlinkat(AT_FDCWD, use, buf, size);
        return r_readlinkat(dirfd, path, buf, size);
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char resolved[PMAX];
    if (resolve_read(relbuf, resolved) != 0) return -1;
    return r_readlinkat(AT_FDCWD, resolved, buf, size);
}

static int meta_resolve_force(const char *path, char *out, int force_backing) {
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int st = virtual_rel_with(use, norm, &rel, force_backing);
    if (st < 0) {
        errno = ENOENT;
        return -1;
    }
    if (st == 0) {
        snprintf(out, PMAX, "%s", use);
        return 0;
    }
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    return resolve_write(relbuf, out, 0);
}

static int meta_resolve(const char *path, char *out) {
    return meta_resolve_force(path, out, 0);
}

int chmod(const char *path, mode_t mode) {
    ensure_init();
    if (!g_enabled) return r_chmod(path, mode);
    char out[PMAX];
    if (meta_resolve(path, out) != 0) return -1;
    vlog("chmod %s -> %s (%o)\n", path, out, mode);
    return r_chmod(out, mode);
}

int fchmodat(int dirfd, const char *path, mode_t mode, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_fchmodat(dirfd, path, mode, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_fchmodat(dirfd, path, mode, flags);
    char out[PMAX];
    if (meta_resolve_force(abs, out, path[0] != '/') != 0) return -1;
    return r_chmod(out, mode);
}

int chown(const char *path, uid_t uid, gid_t gid) {
    ensure_init();
    if (!g_enabled) return r_chown(path, uid, gid);
    char out[PMAX];
    if (meta_resolve(path, out) != 0) return -1;
    return r_chown(out, uid, gid);
}

int lchown(const char *path, uid_t uid, gid_t gid) {
    ensure_init();
    if (!g_enabled) return r_lchown(path, uid, gid);
    char out[PMAX];
    if (meta_resolve(path, out) != 0) return -1;
    return r_lchown(out, uid, gid);
}

int fchownat(int dirfd, const char *path, uid_t uid, gid_t gid, int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_fchownat(dirfd, path, uid, gid, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_fchownat(dirfd, path, uid, gid, flags);
    char out[PMAX];
    if (meta_resolve_force(abs, out, path[0] != '/') != 0) return -1;
    return r_chown(out, uid, gid);
}

int truncate(const char *path, off_t len) {
    ensure_init();
    if (!g_enabled) return r_truncate(path, len);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_truncate(use, len);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char out[PMAX];
    if (resolve_write(relbuf, out, 0) != 0) return -1;
    return r_truncate(out, len);
}

int truncate64(const char *path, __off64_t len) {
    ensure_init();
    if (!g_enabled) return r_truncate64(path, len);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return -1;
    }
    if (vst == 0) return r_truncate64(use, len);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char out[PMAX];
    if (resolve_write(relbuf, out, 0) != 0) return -1;
    return r_truncate64(out, len);
}

int utimensat(int dirfd, const char *path, const struct timespec times[2], int flags) {
    ensure_init();
    if (!g_enabled || !path || at_raw_passthrough(dirfd, path))
        return r_utimensat(dirfd, path, times, flags);
    char abs[PMAX];
    if (build_abs(dirfd, path, abs) != 0) return r_utimensat(dirfd, path, times, flags);
    char out[PMAX];
    if (meta_resolve_force(abs, out, path[0] != '/') != 0) return -1;
    return r_utimensat(AT_FDCWD, out, times, flags);
}

char *realpath(const char *path, char *resolved) {
    ensure_init();
    if (!g_enabled) return r_realpath(path, resolved);
    char rdir[PMAX];
    const char *use = redirect_or(path, rdir);
    char norm[PMAX];
    const char *rel = NULL;
    int vst = virtual_rel(use, norm, &rel);
    if (vst < 0) {
        errno = ENOENT;
        return NULL;
    }
    if (vst == 0) return r_realpath(use, resolved);
    char relbuf[PMAX];
    snprintf(relbuf, sizeof relbuf, "%s", rel);
    char out[PMAX];
    if (resolve_read(relbuf, out) != 0) return NULL;
    vlog("realpath %s -> %s\n", path, out);
    return r_realpath(out, resolved);
}

ssize_t getdents64(int fd, void *dirp, size_t count) {
    ensure_init();
    if (g_enabled && g_log_fd >= 0) {
        char p[PMAX];
        if (fd_path(fd, p) == 0) vlog("getdents64 fd=%d %s\n", fd, p);
    }
    return r_getdents64(fd, dirp, count);
}

ssize_t getdents(int fd, void *dirp, size_t count) {
    ensure_init();
    if (g_enabled && g_log_fd >= 0) {
        char p[PMAX];
        if (fd_path(fd, p) == 0) vlog("getdents fd=%d %s\n", fd, p);
    }
    return r_getdents(fd, dirp, count);
}

// glibc fortify wrappers.
int __open_2(const char *path, int flags) { return open(path, flags); }
int __open64_2(const char *path, int flags) { return open(path, flags); }
int __openat_2(int dirfd, const char *path, int flags) { return openat(dirfd, path, flags); }
int __openat64_2(int dirfd, const char *path, int flags) { return openat(dirfd, path, flags); }

// ---------------------------------------------------------------------------
// fork safety: child must not inherit a locked mutex
// ---------------------------------------------------------------------------

static void atfork_child(void) {
    pthread_mutex_init(&g_wo_lock, NULL);
    pthread_mutex_init(&g_vdir_lock, NULL);
    g_vdirs = NULL;
    g_log_fd = -1;
}

__attribute__((constructor)) static void vfs_constructor(void) {
    pthread_atfork(NULL, NULL, atfork_child);
    ensure_init();
}
