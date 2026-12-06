pub mod activity;
pub mod active_mouse;
pub mod app;
pub mod audio;
pub mod changelog;
pub mod conflict_apps;
pub mod credits;
pub mod autostart;
mod game_watcher;
pub mod games;
mod fine_timer;
pub mod hid;
pub mod hid_access;
mod hotplug;
pub mod logging;
pub mod marketplace;
pub mod native_window;
pub mod obs;
pub mod overlay;
pub mod presence_text;
pub mod proc;
pub mod tray;
pub mod profiles;
mod turnscale;
mod turnscale_auto;
mod turnscale_capture;
mod turnscale_vision;
#[cfg(windows)]
mod turnscale_wgc;
mod turnscale_import;
mod turnscale_steam;
pub mod settings;
pub mod single_instance;
pub mod supported_catalog;
pub mod supported_devices;
pub mod theme;
pub mod update_check;
pub mod usb_topology;
mod write_safety;
pub mod rescue_hotkey;
#[cfg(windows)]
mod wallpaper_win;

pub mod i18n;
mod i18n_app;
mod i18n_device;

rust_i18n::i18n!("locales", fallback = "en");
