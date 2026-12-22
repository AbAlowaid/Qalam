//! Shared drawing, text, widgets and editor contracts for the native Warraq suite.
#![allow(clippy::collapsible_match, clippy::too_many_arguments)]
pub mod clipboard;
#[cfg(test)]
mod demo;
pub mod dialogs;
pub mod edit;
pub mod editor;
pub mod gfx;
mod icon_data;
pub mod path;
pub mod text;
pub mod theme;
pub mod ui;
pub mod window;
