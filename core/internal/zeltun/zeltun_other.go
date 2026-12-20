//go:build !windows

package zeltun

import "errors"

// Start is Windows-only; the setting is hidden on other platforms.
func Start(Options) error {
	return errors.New("the Zeltun engine is only available on Windows")
}

func Stop() error { return nil }

func PollLog() (uint8, string, bool) { return 0, "", false }

func LogLoop(done <-chan struct{}, _ func(string)) {
	<-done
}
