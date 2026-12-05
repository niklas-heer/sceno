package export

import (
	"crypto/rand"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
)

// CheckOutputPath refuses destinations that would destroy a diagram source:
// any .kdl path (directly or through a symlink) and any path naming the same
// file as source, including symlinks and hard links. Source may be empty.
func CheckOutputPath(path, source string) error {
	if isSpecPath(path) {
		return fmt.Errorf("refusing to export to %s: .kdl paths are reserved for diagram sources; choose another -o path", path)
	}
	if resolved, err := filepath.EvalSymlinks(path); err == nil && isSpecPath(resolved) {
		return fmt.Errorf("refusing to export to %s: it links to the .kdl file %s", path, resolved)
	}
	if source == "" {
		return nil
	}
	in, inErr := os.Stat(source)
	out, outErr := os.Stat(path)
	if inErr == nil && outErr == nil && os.SameFile(in, out) {
		return fmt.Errorf("refusing to export to %s: it is the same file as the input %s", path, source)
	}
	return nil
}

func isSpecPath(path string) bool {
	return strings.EqualFold(filepath.Ext(path), ".kdl")
}

// writeOutput stages data next to the destination and renames it into place,
// so a failed export never leaves a truncated or empty file behind.
func writeOutput(path, source string, data []byte) (err error) {
	if err := CheckOutputPath(path, source); err != nil {
		return err
	}
	target := path
	if resolved, err := filepath.EvalSymlinks(path); err == nil {
		target = resolved // keep writing through existing output links
	}
	existing, statErr := os.Stat(target)
	switch {
	case statErr == nil && !existing.Mode().IsRegular():
		return os.WriteFile(target, data, 0o644) // pipes and devices cannot be replaced
	case statErr == nil && existing.Mode().Perm()&0o222 == 0:
		return &fs.PathError{Op: "open", Path: path, Err: fs.ErrPermission}
	case statErr != nil && !errors.Is(statErr, fs.ErrNotExist):
		return statErr
	}
	staged := filepath.Join(filepath.Dir(target), ".sceno-export-"+rand.Text()+".tmp")
	file, err := os.OpenFile(staged, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0o644)
	if err != nil {
		return err
	}
	defer func() {
		if err != nil {
			_ = file.Close()
			_ = os.Remove(staged)
		}
	}()
	if existing != nil {
		if err := file.Chmod(existing.Mode().Perm()); err != nil {
			return err
		}
	}
	if _, err := file.Write(data); err != nil {
		return err
	}
	if err := file.Sync(); err != nil {
		return err
	}
	if err := file.Close(); err != nil {
		return err
	}
	return os.Rename(staged, target)
}
