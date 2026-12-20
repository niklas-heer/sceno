//go:build ignore

// Run on Linux from the repository root with both release binaries built.
// Each sample starts a new process. Linux reports ru_maxrss in KiB.
package main

import (
	"fmt"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"slices"
	"syscall"
	"time"
)

func main() {
	if runtime.GOOS != "linux" {
		log.Fatal("This benchmark reads Linux peak RSS.")
	}
	tmp, err := os.MkdirTemp("rust/target", "measure-")
	if err != nil {
		log.Fatal(err)
	}
	defer os.RemoveAll(tmp)
	engines := []string{"./output/sceno-go", "rust/target/release/sceno"}
	fmt.Println("input,command,binary,samples,median_ms,median_peak_kib")
	for _, name := range []string{"relative-placement", "self-service", "slides-demo"} {
		for _, command := range []string{"validate", "render"} {
			samples := 9
			var elapsed [2][]time.Duration
			var memory [2][]int64
			if command == "render" {
				samples = 5
			}
			for i := 0; i <= samples; i++ {
				for j := range engines {
					idx := (i + j) % 2
					bin := engines[idx]
					args := []string{command, "-i", "examples/" + name + ".kdl"}
					if command == "render" {
						args = append(args, "--all", "-o", filepath.Join(tmp, fmt.Sprint(idx)))
					} else {
						args = append(args, "--json")
					}
					cmd := exec.Command(bin, args...)
					start := time.Now()
					if err := cmd.Run(); err != nil {
						log.Fatalf("%s: %v", cmd, err)
					}
					duration := time.Since(start)
					if i > 0 {
						elapsed[idx] = append(elapsed[idx], duration)
						memory[idx] = append(memory[idx], cmd.ProcessState.SysUsage().(*syscall.Rusage).Maxrss)
					}
				}
			}
			for j, bin := range engines {
				slices.Sort(elapsed[j])
				slices.Sort(memory[j])
				fmt.Printf("%s,%s,%s,%d,%.2f,%d\n", name, command, bin, samples, float64(elapsed[j][samples/2])/float64(time.Millisecond), memory[j][samples/2])
			}
		}
	}
}
