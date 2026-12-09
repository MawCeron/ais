//! Tray icon (ADR-010) as a StatusNotifierItem, the D-Bus tray protocol
//! shown by KDE, waybar, noctalia and most wlroots bars. GNOME shows it
//! only with the AppIndicator extension.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::Duration;

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use ksni::{Icon, MenuItem, ToolTip};

use crate::platform::{Result, TrayAction};

const ICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/ais-symbolic.svg"));
const ICON_SOON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icons/ais-soon-symbolic.svg"));
/// Sizes offered to the tray host, which picks the closest one.
const ICON_SIZES: [u32; 3] = [16, 32, 64];

struct SniTray {
    status: String,
    soon: bool,
    icon: Vec<Icon>,
    icon_soon: Vec<Icon>,
    config_path: PathBuf,
    actions: Sender<TrayAction>,
}

pub struct Tray(Handle<SniTray>);

impl Tray {
    pub fn spawn(config_path: PathBuf, actions: Sender<TrayAction>) -> Result<Self> {
        let tray = SniTray {
            status: String::new(),
            soon: false,
            icon: render_icon(ICON)?,
            icon_soon: render_icon(ICON_SOON)?,
            config_path,
            actions,
        };
        // At login the daemon can start before the bar that hosts tray
        // icons; this registers the icon whenever a host shows up.
        Ok(Tray(tray.assume_sni_available(true).spawn()?))
    }

    /// `soon`: an interrupt is minutes away; shown with the amber icon.
    pub fn set_status(&self, status: String, soon: bool) {
        self.0.update(|tray| {
            tray.status = status;
            tray.soon = soon;
        });
    }
}

impl ksni::Tray for SniTray {
    fn id(&self) -> String {
        "ais".into()
    }

    fn title(&self) -> String {
        "AIS".into()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        if self.soon { self.icon_soon.clone() } else { self.icon.clone() }
    }

    fn watcher_offline(&self, reason: ksni::OfflineReason) -> bool {
        eprintln!("ais: no tray host yet ({reason:?}); the icon appears when one starts");
        true
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "AIS".into(), description: self.status.clone(), ..Default::default() }
    }

    /// No pause or snooze entry on purpose (FR-11).
    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem { label: self.status.clone(), enabled: false, ..Default::default() }.into(),
            MenuItem::Separator,
            StandardItem {
                label: "Edit config".into(),
                activate: Box::new(|tray: &mut Self| open_config(&tray.config_path)),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Reload config".into(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.actions.send(TrayAction::Reload);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|tray: &mut Self| {
                    let _ = tray.actions.send(TrayAction::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Opens the config with the default app, passing on the tray host's
/// activation token so Wayland lets the editor take focus, even when it's
/// an already-running instance that receives the file. Hosts that don't
/// send one (noctalia) leave the editor unfocused.
fn open_config(path: &Path) {
    // The host may deliver the token just after the click event.
    let token = ksni::current_xdg_activation_token().or_else(|| {
        std::thread::sleep(Duration::from_millis(1));
        ksni::current_xdg_activation_token()
    });
    let mut command = Command::new("xdg-open");
    command.arg(path);
    match &token {
        Some(token) => {
            command.env("XDG_ACTIVATION_TOKEN", token).env("DESKTOP_STARTUP_ID", token);
        }
        None => eprintln!("ais: tray host sent no activation token; the editor may open without focus"),
    }
    if let Err(err) = command.spawn() {
        eprintln!("ais: cannot open {}: {err}", path.display());
    }
}

/// Rasterizes an embedded SVG at every `ICON_SIZES` size, as the
/// straight-alpha ARGB (network byte order) that StatusNotifierItem wants.
fn render_icon(svg: &[u8]) -> Result<Vec<Icon>> {
    ICON_SIZES
        .iter()
        .map(|&size| {
            let pixmap = crate::platform::render_svg(svg, size)?;
            let data = pixmap
                .pixels()
                .iter()
                .flat_map(|pixel| {
                    let c = pixel.demultiply();
                    [c.alpha(), c.red(), c.green(), c.blue()]
                })
                .collect();
            Ok(Icon { width: size as i32, height: size as i32, data })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icons_render_at_every_size() {
        for svg in [ICON, ICON_SOON] {
            let icons = render_icon(svg).unwrap();
            assert_eq!(icons.len(), ICON_SIZES.len());
            for icon in icons {
                assert_eq!(icon.data.len(), (icon.width * icon.height * 4) as usize);
                assert!(icon.data.chunks(4).any(|argb| argb[0] > 0), "icon is fully transparent");
            }
        }
    }
}
