#include <cstdio>
#include <cstdint>
#include <cstring>
#include <cstdlib>
#include <string>
#include <vector>
#include <fcntl.h>
#include <unistd.h>

struct Region { uint64_t start, end, off; char perms[5]; std::string path; };

static std::vector<Region> maps(int pid) {
    std::vector<Region> out;
    char p[64]; snprintf(p, sizeof(p), "/proc/%d/maps", pid);
    FILE* f = fopen(p, "r");
    if (!f) return out;
    char line[1024];
    while (fgets(line, sizeof(line), f)) {
        Region r{};
        char path[512] = {0};
        int n = sscanf(line, "%lx-%lx %4s %lx %*s %*s %511[^\n]", &r.start, &r.end, r.perms, &r.off, path);
        if (n >= 4) { r.path = path; out.push_back(r); }
    }
    fclose(f);
    return out;
}

static bool read_mem(int fd, uint64_t addr, void* buf, size_t n) {
    ssize_t r = pread(fd, buf, n, (off_t)addr);
    return r == (ssize_t)n;
}

int main(int argc, char** argv) {
    if (argc < 3) { fprintf(stderr, "usage: slprobe <pid> <needle> [needle...]\n"); return 2; }
    int pid = atoi(argv[1]);
    auto regs = maps(pid);
    uint64_t wbase = 0;
    for (auto& r : regs) if (r.path.find("wrapper.node") != std::string::npos) { wbase = r.start; break; }
    printf("wrapper base: 0x%lx\n", (unsigned long)wbase);
    char mp[64]; snprintf(mp, sizeof(mp), "/proc/%d/mem", pid);
    int fd = open(mp, O_RDONLY);
    if (fd < 0) { perror("open mem"); return 1; }

    std::vector<uint64_t> names;
    for (int a = 2; a < argc; ++a) {
        const char* needle = argv[a];
        size_t nl = strlen(needle);
        printf("== %s\n", needle);
        for (auto& r : regs) {
            if (r.perms[0] != 'r') continue;
            size_t len = (size_t)(r.end - r.start);
            if (len > 256u * 1024 * 1024) continue;
            std::vector<uint8_t> buf(len);
            if (!read_mem(fd, r.start, buf.data(), len)) continue;
            for (size_t i = 0; i + nl <= len; ++i) {
                if (memcmp(buf.data() + i, needle, nl) == 0) {
                    uint64_t addr = r.start + i;
                    printf("  str 0x%lx off 0x%lx %s\n", (unsigned long)addr, (unsigned long)(addr - wbase), r.path.c_str());
                    names.push_back(addr);
                }
            }
        }
    }

    printf("== pointers to name strings\n");
    for (auto& r : regs) {
        if (r.perms[0] != 'r') continue;
        size_t len = (size_t)(r.end - r.start);
        if (len > 256u * 1024 * 1024) continue;
        std::vector<uint8_t> buf(len);
        if (!read_mem(fd, r.start, buf.data(), len)) continue;
        for (size_t i = 0; i + 8 <= len; i += 8) {
            uint64_t v; memcpy(&v, buf.data() + i, 8);
            for (uint64_t n : names) {
                if (v == n) {
                    printf("  ptr 0x%lx -> 0x%lx off 0x%lx %s\n", (unsigned long)(r.start + i), (unsigned long)n, (unsigned long)(r.start + i - wbase), r.path.c_str());
                }
            }
        }
    }
    close(fd);
    return 0;
}
