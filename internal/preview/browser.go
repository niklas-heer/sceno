package preview

import (
	"fmt"
	"os"
	"os/exec"
	"runtime"
)

// openURL starts the platform browser launcher without waiting for it. Some
// launchers stay in the foreground for as long as the browser runs, which must
// not delay serving or shutdown. Leaving stdio nil connects it to the null
// device, and a separate process group keeps terminal signals away.
func openURL(url string) error {
	var command *exec.Cmd
	switch runtime.GOOS {
	case "darwin":
		command = exec.Command("open", url)
	case "windows":
		command = exec.Command("rundll32", "url.dll,FileProtocolHandler", url)
	default:
		command = exec.Command("xdg-open", url)
	}
	detach(command)
	if err := command.Start(); err != nil {
		return err
	}
	go func() {
		if err := command.Wait(); err != nil {
			fmt.Fprintf(os.Stderr, "Could not open browser: %v. Open the URL above.\n", err)
		}
	}()
	return nil
}
