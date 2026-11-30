# ZERO Product Decisions

These decisions were confirmed by the project owner on 2026-11-30.

## Voice and language

- v1 recognizes Indian English only.
- Tamil is deferred to a later release so the first model and vocabulary remain focused.
- Direct command recognition is preferred; a full speech transcript is not required.
- Wake phrase: Hey Zero.

## Package management

- Flatpak is not part of the owner's current environment and is out of scope for the initial update workflow.
- Supported package tools: pacman, yay and paru.
- Spoken command 'update pacman' selects pacman; 'update yay' selects yay; 'update paru' selects paru.
- 'update system' is intended to cover official repository packages and AUR packages using the three installed tools.
- pacman performs the official repository upgrade once. AUR helpers must be constrained to AUR-only mode during the combined workflow to avoid repeating the repository upgrade.
- If only one AUR helper is available, prefer yay when installed; if yay is absent, use the available supported helper and report that choice.
- When both yay and paru are installed, ZERO may run each AUR-only update step as requested, but must explain that both helpers operate on the same system-wide AUR package set; the second may have nothing left to update.
- Before implementing the combined workflow, inspect the installed versions and verify the exact supported AUR-only flags for those versions.

## Confirmation and administrator authentication

- Destructive file/package operations require spoken confirmation before execution.
- Restart and shutdown require spoken confirmation.
- Confirmation is tied to the exact pending action and expires after a short timeout.
- Administrator credentials are never captured from speech. Use a trusted Polkit agent or secure terminal authentication prompt.

## Music

- Default 'play music' behaviour: open Spotify Web Player in Firefox.
- 'Play <song>' searches Spotify for the requested title.
- Pause, resume, next and previous use MPRIS/media-session integration where available.
- Avoid opening duplicate Spotify tabs when an existing player session can be reused.
- Report success only after playback state is verified.

## Desktop and distribution portability

- ZERO must not be hard-coded to BSPWM or X11.
- The first implementation targets the current CachyOS/BSPWM/X11 environment.
- Future desktop environments are supported through adapters and runtime capability detection.