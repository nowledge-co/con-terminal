#include <ghostty/vt.h>
#include <stdio.h>
#include <string.h>

static bool append(void *userdata, const uint8_t *data, size_t len) {
    return fwrite(data, 1, len, userdata) == len;
}

int main(void) {
    GhosttyTerminal terminal;
    if (ghostty_terminal_new(NULL, &terminal, 100, 36) != GHOSTTY_SUCCESS) {
        return 1;
    }
    const char *bytes = "\033[?1049h\033[2J\033[H\033[31mClaude · 你好 🧑🏽‍💻\033[0m\r\nWaiting for input";
    ghostty_terminal_vt_write(terminal, (const uint8_t *)bytes, strlen(bytes));
    const GhosttyResult result = ghostty_snapshot_encode(terminal, (GhosttyWriter){append, stdout});
    ghostty_terminal_free(terminal);
    return result == GHOSTTY_SUCCESS ? 0 : 1;
}
