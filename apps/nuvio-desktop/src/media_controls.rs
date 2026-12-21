//! Windows mediekontroller (SMTC) og medietaster via `souvlaki`.
//!
//! Windows ser appen som en afspiller, naar et HWND er givet. Tastaturets
//! play/pause og andre medietaster bliver sendt til `on_event`.

use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};

pub struct MediaHandle {
    controls: MediaControls,
}

// SMTC-objekterne er agile COM-objekter og maa kaldes fra flere traade.
unsafe impl Send for MediaHandle {}

impl MediaHandle {
    /// Opretter mediekontroller til vinduet `hwnd` og lytter efter medietaster.
    pub fn new(
        hwnd: Option<*mut std::ffi::c_void>,
        on_event: impl Fn(MediaControlEvent) + Send + 'static,
    ) -> Option<Self> {
        let config = PlatformConfig {
            dbus_name: "nuvio_rust",
            display_name: "Nuvio-rust",
            hwnd,
        };
        let mut controls = MediaControls::new(config).ok()?;
        controls.attach(on_event).ok()?;
        Some(Self { controls })
    }

    pub fn set_metadata(&mut self, title: &str, artist: &str) {
        let _ = self.controls.set_metadata(MediaMetadata {
            title: Some(title),
            artist: Some(artist),
            ..Default::default()
        });
    }

    pub fn set_playback(&mut self, playing: bool, position_secs: f64) {
        let progress = Some(MediaPosition(Duration::from_secs_f64(
            position_secs.max(0.0),
        )));
        let playback = if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        let _ = self.controls.set_playback(playback);
    }

    pub fn clear(&mut self) {
        let _ = self.controls.set_playback(MediaPlayback::Stopped);
    }
}
