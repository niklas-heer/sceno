//go:build !unix

package preview

import "os/exec"

func detach(*exec.Cmd) {}
