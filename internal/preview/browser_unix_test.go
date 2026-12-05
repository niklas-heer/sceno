//go:build unix

package preview

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/niklas-heer/sceno/internal/starter"
)

func TestServeStopsWhileBrowserLauncherKeepsRunning(t *testing.T) {
	dir := t.TempDir()
	pidFile := filepath.Join(dir, "launcher.pid")
	script := "#!/bin/sh\necho $$ > '" + pidFile + ".tmp'\nmv '" + pidFile + ".tmp' '" + pidFile + "'\nexec sleep 30\n"
	for _, name := range []string{"xdg-open", "open"} {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(script), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	t.Setenv("PATH", dir+string(os.PathListSeparator)+os.Getenv("PATH"))
	source, err := starter.Source("")
	if err != nil {
		t.Fatal(err)
	}
	input := filepath.Join(dir, "diagram.kdl")
	if err := os.WriteFile(input, []byte(source), 0o644); err != nil {
		t.Fatal(err)
	}

	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { done <- Serve(ctx, input, 0, true) }()

	var pid int
	for deadline := time.Now().Add(10 * time.Second); pid == 0; time.Sleep(10 * time.Millisecond) {
		if data, err := os.ReadFile(pidFile); err == nil {
			pid, _ = strconv.Atoi(strings.TrimSpace(string(data)))
		}
		if time.Now().After(deadline) {
			t.Fatal("browser launcher did not start")
		}
	}
	t.Cleanup(func() { _ = syscall.Kill(-pid, syscall.SIGKILL) })

	if group, err := syscall.Getpgid(pid); err != nil || group != pid {
		t.Errorf("launcher process group = %d, want its own (%d): %v", group, pid, err)
	}
	cancel()
	select {
	case err := <-done:
		if err != nil {
			t.Fatal(err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("Serve blocked on the browser launcher")
	}
	if err := syscall.Kill(pid, 0); err != nil {
		t.Errorf("shutdown should leave the browser running: %v", err)
	}
}
