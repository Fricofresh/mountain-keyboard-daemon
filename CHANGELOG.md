# Changelog
## 0.2.1
* Fixes the keyboard clock drifting out of sync with the system time. The keyboard only asks for a time update when it has no valid time at all, so the daemon now pushes the system time to it every minute (aligned to the minute boundary) and always responds to a time check with the current time. Covers drift, suspend/resume, NTP corrections and DST changes.
* Switches the dial display's initial menu to the clock when the keyboard connects, so it automatically comes up showing the time.
* Stops flooding the audio server with sink introspection queries. The daemon previously re-queried the full sink list on every keyboard keepalive (once per second) while the dial showed the volume display; it now caches the volume and only re-queries when a PulseAudio change event signals that something actually changed.
## 0.2.0
* Adds volume syncing through libpulse binding. Gated behind a feature flag but enabled by default (use `--no-default-features` to disable it)
## 0.1.0
* Initial release
* Supports time syncing to media dock