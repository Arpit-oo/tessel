//! Media and volume keys, sent as the Windows virtual keys VK_MEDIA_* / VK_VOLUME_*.
use super::Key;
use enigo::{Direction, Enigo, Keyboard};
use tessel_core::config::MediaCmd;

pub fn media_key(c: MediaCmd) -> Key {
    match c {
        MediaCmd::PlayPause => Key::MediaPlayPause,
        MediaCmd::Next => Key::MediaNextTrack,
        MediaCmd::Prev => Key::MediaPrevTrack,
        MediaCmd::VolUp => Key::VolumeUp,
        MediaCmd::VolDown => Key::VolumeDown,
        MediaCmd::Mute => Key::VolumeMute,
    }
}

pub(super) fn send(e: &mut Enigo, c: MediaCmd) -> anyhow::Result<()> {
    e.key(media_key(c), Direction::Click)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_media_virtual_keys() {
        assert_eq!(media_key(MediaCmd::PlayPause), Key::MediaPlayPause);
        assert_eq!(media_key(MediaCmd::Next), Key::MediaNextTrack);
        assert_eq!(media_key(MediaCmd::Prev), Key::MediaPrevTrack);
        assert_eq!(media_key(MediaCmd::VolUp), Key::VolumeUp);
        assert_eq!(media_key(MediaCmd::VolDown), Key::VolumeDown);
        assert_eq!(media_key(MediaCmd::Mute), Key::VolumeMute);
    }
}
