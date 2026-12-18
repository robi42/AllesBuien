# Changelog

All notable changes to AllesBuien are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). From 0.2.0 on, each
release's section is the text of its annotated tag and of its GitHub release notes.
Changes not yet released collect under Unreleased, and the release that ships them
renames that section after itself and its date.

## [Unreleased]

## [0.3.3] - 2026-12-18

### Security

- A radar frame already on disk now goes through the same checks as a downloaded one each time it
  is read. One that is too large, in bytes or in pixels, or is not a whole PNG, is deleted and
  downloaded again, and anything in it but the picture is left out. 0.3.1 and 0.3.2 checked only
  what they downloaded, so a hostile frame that an older version had stored could still use up
  memory after an update, if Buienradar named its run again.

## [0.3.2] - 2026-12-13

### Changed

- The window opens at no more than nine tenths of the screen below the bar, in either direction,
  so the title bar Omarchy gives a floating window no longer runs into the bar where the screen
  would barely hold the window: on a 1536×960 laptop panel at a text size of 14 px it now opens
  837 px tall rather than 887. Where the screen has room to spare, it opens at the size it always
  did.
- On a desktop with two monitors, the window opened on the smaller one no longer grows to fit the
  larger one: Qt names the larger monitor for a moment after showing the window, and the window
  kept the size it grew to. While it opens, a later screen can now make it smaller but not larger.
- The optional Hyprland lines in the README now open the floating window in the middle of the
  screen below the bar, with `center = true`, as Omarchy opens its own floating windows.

## [0.3.1] - 2026-12-13

### Security

- The app now sends a request only to Buienradar over HTTPS, its subdomains included, or to the
  server an `ALLESBUIEN_*_URL` variable names, for the requests that variable configures. The
  radar's metadata names the address of every frame, and any answer can be a redirect, and 0.3.0
  and earlier requested both unread, so a hostile or tampered answer could have the app send
  requests to services on the same machine or its local network. The Omarchy plugin marketplace's
  review of 0.3.0 found this for the radar's frames. The same held for redirects of the feed and
  the condition icons, and for the rain expectation's, which carry the location and which 0.3.0
  held to HTTPS but not to Buienradar. A feed, rain or radar answer that leads elsewhere now fails
  its refresh, and the status line says the data from Buienradar was unexpected.
- An answer can no longer make the window itself request anything. A forecast icon whose address
  named no condition code was handed to Qt as the feed published it, and Qt also loads the images
  that markup in a text names, so a station name, a weather description or a time in the rain
  expectation could do the same. Such an icon's slot now stays empty, and all text is drawn as
  plain text.
- A rain expectation row whose time is not a clock time shows as `?` in the rain summary and in
  notifications, where some desktops read markup, rather than as the text it carried.
- The radar cache on disk holds at most three runs, any that failed part-way included. 0.3.0 and
  earlier removed old runs only once a new one was complete, so while none completed, through one
  frame that kept failing as much as through a hostile answer, every new run added its frames and
  nothing was removed. Runs now go in the order they were written rather than by the date they
  carry, so one dated far ahead no longer stays for good.
- A radar frame or a condition icon is now accepted only if it is a whole PNG of at most 2048 or
  512 pixels a side, and only the parts that make up the picture are kept. A file well inside its
  size limit could unpack to hundreds of megabytes of pixels or text. A frame that fails this
  fails the refresh as a failed download does, and an icon's slot stays empty. Icons an earlier
  version stored are checked too. Its radar frames are not, and are gone after three new runs.
- An error that quotes an answer is written to the log cut to 1 000 characters, with its control
  characters replaced, rather than as it came.
- The `serde_json` crate is at 1.0.157, which fixes RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659. The first two need the crate's `raw_value` feature, which AllesBuien does
  not turn on, and the third a map keyed by `bool`, which it never reads, so 0.3.0 was not
  exposed, but it shipped an affected version.

### Fixed

- A rain notification no longer leaves a finished `notify-send` process listed until the app exits.

## [0.3.0] - 2026-12-01

### Added

- Text size following. The window zooms its whole content with `omarchy-display-text-size`
  within about two seconds, by the size over Omarchy's default of 12 px. Its minimum size follows
  the zoom, smaller below 12 px and larger above, and the zoom is capped where that minimum would
  no longer fit the screen less Omarchy's bar. The window opens at the zoomed size, fitted to the
  monitor it opens on, and at 12 px is exactly as before.
- Build provenance for the release package: an attestation, signed by the release workflow, that
  ties the package's digest to the run that built it, the tag, and its commit. SECURITY.md shows
  how `gh attestation verify` checks it. The bar widget's own check, the committed digest, is
  unchanged.

### Changed

- The rain expectation is read from `gps.buienradar.nl/getrr.php`, the address Buienradar's
  free-data terms give for it. 0.2.0 read `gpsgadget.buienradar.nl`, where getrr.php used to
  forward. It now forwards the request, which carries the location, to `gadgets.buienradar.nl`,
  and the app follows that forward over HTTPS only.
- The release package is built against the packages Omarchy's stable mirror serves, the ones
  `omarchy-update` keeps a machine on Omarchy's default stable channel at, rather than Arch's
  current ones, and CI tests on the same packages. The bar widget refuses a package built against
  a newer Qt than the one installed, and that channel serves Arch's packages weeks after Arch
  does: this release's first build, against Arch's Qt 6.12.1 while the channel served 6.12.0,
  would have been refused on every machine on that channel kept current with `omarchy-update`,
  and was never published.

### Fixed

- After an update made from the bar icon, the icon no longer keeps the urgent colour until the
  next click, as 0.2.0's did. After a click that opens the floating terminal, the widget checks
  again every five seconds, on every monitor, until the app is current or ten minutes have
  passed, so the icon returns to its ordinary colour within about five seconds of the update
  finishing. An update that finishes more than ten minutes after the click still waits for the
  next click.
- The bar widget leaves alone an `allesbuien` that another package provides under its own name,
  such as an `allesbuien-bin`, and opens it on a click, as it already did for any other package's
  binary. 0.2.0's check took that package's files for its own and failed, dimming the icon and
  saying the check had failed. AllesBuien publishes no such package yet.
- The notice for a location outside the Dutch radar no longer says the map stays empty, as
  0.2.0's did. The radar plays there as it does anywhere and only the place's marker is missing,
  so the notice now says that instead.

### Security

- Every answer from Buienradar is read under a limit for its kind, and a radar run accepts at
  most 32 frames. The Omarchy plugin marketplace's review of 0.2.0 noted that nothing limited the
  size of a radar run, and the same held for every answer: 0.2.0 read each answer whole, bounded
  only by its timeout, and downloaded every frame the radar's metadata listed, so an unusually
  large answer could exhaust memory or disk space. An answer past its limit is now refused,
  before its body is read when it declares its length, and fails its request like any other
  failure; metadata listing more frames is cut to its first 32. The limits cap one answer and
  one run, not the radar cache on disk as a whole; SECURITY.md lists them, the measurements
  behind them, and what they leave unbounded.
- The `url` crate is at 2.5.9, which fixes RUSTSEC-2026-0592: `Url::origin()` overflowed the
  stack on a URL nesting many `blob:` prefixes. Nothing in AllesBuien or the HTTP crates it uses
  calls `Url::origin()`, so 0.2.0 was not exposed, but it shipped the affected version.

## [0.2.0] - 2026-10-29

### Added

- An Omarchy bar launcher. `manifest.json` and `plugin/BarWidget.qml` make this repository an
  Omarchy plugin: a single radar-screen button (the Nerd Font glyph `nf-md-radar`) that focuses the
  open AllesBuien window, launches it, or — while the app is not installed — opens Omarchy's
  floating terminal, downloads the release package `plugin/release.sha256` pins, checks it
  against that digest, and installs it with pacman. A package built against a newer Qt than the
  one installed, which the app may not start on, is refused before the password prompt, with a
  pointer to `omarchy-update`. Once `omarchy plugin update` brings a newer pin, the button turns
  the bar's urgent colour and the same click updates the app; an install the widget does not own
  is only ever launched. It sits beside the built-in weather pill without replacing it.
- Location following. The window adopts `~/.local/state/omarchy/settings/weather.json` within
  about two seconds of `omarchy-weather-location` rewriting or clearing it, and says which of the
  three sources — environment pin, desktop setting, or Amsterdam-West default — answered. A
  location outside the radar's coverage says so on the map, where 0.1.0 only left the marker off.
- Keyboard control of the radar. Space and Enter play and pause wherever the focus is, Left and
  Right step one frame and pause, Home and End jump to the first and the last frame, and Tab
  moves between the play button and the timeline, which show a focus ring. Escape still closes
  the window.
- Packaging metadata: `pkgdesc`, `url`, and an `optdepends` entry naming libnotify as what the
  rain-soon notifications need.

### Changed

- Releases no longer carry an `allesbuien-debug` package. 0.1.0's sat beside the one package to
  install and held only the symbols stripped from the binary, which running the app never needs.
- Radar transport verbs are drawn as icons rather than words, and the rain-rate key gives its
  widest range room to breathe.
- Feed refreshes retry transient failures on a bounded ladder instead of surfacing the first
  error, and a superseded radar refresh is cancelled rather than raced to completion.
- The weather text no longer waits for condition icons. It is shown as soon as the feed answers,
  with the icons already on disk; the rest download concurrently and appear one by one. A slot
  still waiting for its icon shows a placeholder, and the current-conditions one pulses.
- Radar frames download four at a time instead of one after another, and a frame only partly
  written to disk can no longer be mistaken for a cached one.
- The loading state no longer wears an error's clothes: the notice pulses while a refresh is in
  flight, one failure line is shown, and a stale reading says it may be out of date instead of
  calling itself unavailable.
- The current-conditions header leads with the place name and moves the reading's station and
  time up into its corner.

### Fixed

- A rain-soon notification is sent once for each spell of rain. 0.1.0 repeated it at every
  ten-minute refresh while the rain fell, and before that whenever a new forecast moved the start
  or changed the peak. A spell ends when a refresh finds the next two hours dry, or finds the rain
  beyond the threshold once the cooldown has passed since the announcement, so
  `ALLESBUIEN_NOTIFY_COOLDOWN_MIN` now sets the shortest time an announced spell stays open while
  rain is still forecast.
- A current-conditions icon whose download failed comes back on a later refresh instead of
  staying blank until the condition changes.
- A missing temperature reads as a dash instead of an `Unavailable` cut short to `Unavaila…`.
- A rain-soon notification says rain starts about now instead of in zero minutes.
- The window no longer opens on "Weather unavailable", in the error colour, while its first refresh
  is still under way; the pulsing current-conditions icon already says it is loading.
- Every radar legend bucket gets the equal block the key promises, and the station label drops
  the feed's Dutch `Meetstation` and names only the place.
- The radar animation ends where the rain graph below it does, with the graph's cursor on its
  last bar. The radar counts from its latest image, usually five to fifteen minutes old, while
  the rain expectation counts from the present, so two hours of radar often ended a bar or two
  short of the graph. It now fetches two and a half hours, so that a late run still reaches that
  bar, and plays, steps, and jumps to End only as far as it. Without a rain expectation to
  follow, the whole run plays.
- The package carries the licence notices of the code in it that AllesBuien does not own. Beside
  `LICENSE`, the only licence file 0.1.0's package had, `/usr/share/licenses/allesbuien/` now holds
  `THIRD-PARTY-LICENSES`, with the licences and copyright lines of the Rust crates compiled into
  the binary and a note on the Qt header code it uses, and the Rust standard library's
  `COPYRIGHT-library.html`.

### Security

- rustls 0.23.45 fixes RUSTSEC-2026-0285 (GHSA-2mjx-qc3c-rqvc): a TLS 1.3 handshake message sent
  at the wrong encryption level was accepted, instead of ending the connection, when it shared a
  record with the message that changed the keys. 0.1.0 used the affected rustls 0.23.43 for its
  HTTPS requests to Buienradar. The handshake transcript stays authenticated, so a network
  attacker cannot use the flaw to alter or complete a handshake.
- rustls 0.23.46 fixes four more advisories, RUSTSEC-2026-0346 to RUSTSEC-2026-0349. AllesBuien
  is not affected by any of them, and neither was 0.1.0: they need a custom session store that
  formats its entries with `Debug`, Encrypted Client Hello, rustls's optional `brotli` feature, or
  a post-quantum key exchange to downgrade, while the app keeps rustls's own session cache, sends
  no ECH, builds rustls without `brotli`, and uses the ring provider, whose key exchanges (X25519,
  P-256 and P-384) are all classical.
- webpki-roots 1.0.10 and rustls-webpki 0.103.16 fix RUSTSEC-2026-0381 and RUSTSEC-2026-0382
  (both CVE-2026-111943): certificates issued by distrusted emSign intermediates, whose private
  keys are now publicly known, were accepted. 0.1.0 used the affected webpki-roots 1.0.9 and
  rustls-webpki 0.103.15 for its HTTPS requests to Buienradar, so a network attacker holding one
  of those keys can impersonate Buienradar to it. webpki-roots 1.0.10 no longer bundles the
  intermediates' root, emSign ECC Root CA - G3, and rustls-webpki 0.103.16 refuses any chain
  that contains one of their keys.
- tokio 1.53.3 deprecates the `AsyncFd` constructors that RUSTSEC-2026-0386 reports as unsound:
  they accept a file descriptor the caller does not own, which can end in a use-after-free.
  AllesBuien is not affected, and neither was 0.1.0, which used tokio 1.53.1: nothing in the app
  or in the crates it is built from constructs an `AsyncFd`.
- The release build no longer holds a token that can write to this repository. The workflow's
  checkout left the job's token in the workspace's git configuration while makepkg ran every
  dependency's build script and proc macro, any of which could have used it to push to `main`,
  move a tag, or replace a release's assets; 0.1.0 was built that way. The checkout now keeps no
  credentials, and the build runs in a job whose token can only read. A second job, which runs
  none of the build's code, holds the only token that can write: it makes the source archive from
  a checkout of its own, out of the build's reach, and uploads it and the package to the release.

## [0.1.0] - 2026-09-03

### Added

- A native Omarchy weather application for Dutch conditions: current observations, a five-day
  forecast, minute-resolution rain expectation, an animated Buienradar radar with the viewer's
  location marked, rain-soon desktop notifications, and live Omarchy theme integration.

Bron: Buienradar.nl — weather data is used non-commercially with the attribution its terms
require.

[Unreleased]: https://github.com/robi42/AllesBuien/compare/v0.3.3...HEAD
[0.3.3]: https://github.com/robi42/AllesBuien/compare/v0.3.2...v0.3.3
[0.3.2]: https://github.com/robi42/AllesBuien/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/robi42/AllesBuien/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/robi42/AllesBuien/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/robi42/AllesBuien/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/robi42/AllesBuien/releases/tag/v0.1.0
