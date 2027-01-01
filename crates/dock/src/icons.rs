use crate::i3::DockWindow;
use agents::Provider;
use anyhow::{Context, Result};
use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use x11rb::protocol::xproto::*;

const CLAUDE_PNG: &[u8] = include_bytes!("../assets/claude.png");
const CHATGPT_PNG: &[u8] = include_bytes!("../assets/chatgpt.png");
const GROK_PNG: &[u8] = include_bytes!("../assets/grok.png");

pub struct AgentIcons {
    claude: TextureHandle,
    chatgpt: TextureHandle,
    grok: TextureHandle,
}

impl AgentIcons {
    pub fn load(ctx: &egui::Context) -> Result<Self> {
        Ok(Self {
            claude: load_png(ctx, "agent-claude", CLAUDE_PNG)?,
            chatgpt: load_png(ctx, "agent-chatgpt", CHATGPT_PNG)?,
            grok: load_png(ctx, "agent-grok", GROK_PNG)?,
        })
    }

    pub fn texture(&self, provider: Provider) -> &TextureHandle {
        match provider {
            Provider::Claude => &self.claude,
            Provider::Codex => &self.chatgpt,
            Provider::Grok => &self.grok,
        }
    }
}

pub fn agent_tint(provider: Provider) -> Color32 {
    match provider {
        Provider::Claude => Color32::WHITE,
        Provider::Codex | Provider::Grok => glass::light_text(),
    }
}

fn load_png(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Result<TextureHandle> {
    let image = image::load_from_memory(bytes)
        .with_context(|| format!("nie można wczytać ikony {name}"))?
        .to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let color = ColorImage::from_rgba_unmultiplied(size, image.as_raw());
    Ok(ctx.load_texture(name, color, TextureOptions::LINEAR))
}

pub struct IconCache {
    conn: x11rb::rust_connection::RustConnection,
    atom: Atom,
    textures: HashMap<u32, Option<TextureHandle>>,
}

impl IconCache {
    pub fn new() -> Result<Self> {
        let (conn, _) = x11rb::connect(None)?;
        let atom = conn.intern_atom(false, b"_NET_WM_ICON")?.reply()?.atom;
        Ok(Self {
            conn,
            atom,
            textures: HashMap::new(),
        })
    }

    pub fn refresh(&mut self, windows: &[DockWindow]) {
        let live: HashSet<_> = windows.iter().map(|window| window.window_id).collect();
        self.textures
            .retain(|id, texture| texture.is_some() && live.contains(id));
    }

    pub fn texture(&mut self, ctx: &egui::Context, window_id: u32) -> Option<TextureHandle> {
        if let Some(texture) = self.textures.get(&window_id) {
            return texture.clone();
        }
        let texture = self.load(window_id).ok().flatten().map(|image| {
            ctx.load_texture(format!("win-{window_id}"), image, TextureOptions::LINEAR)
        });
        self.textures.insert(window_id, texture.clone());
        texture
    }

    fn load(&self, window_id: u32) -> Result<Option<ColorImage>> {
        let reply = self
            .conn
            .get_property(false, window_id, self.atom, AtomEnum::CARDINAL, 0, 1 << 20)?
            .reply()?;
        let Some(data) = reply.value32() else {
            return Ok(None);
        };
        let values: Vec<u32> = data.collect();
        best_icon(&values)
    }
}

fn best_icon(values: &[u32]) -> Result<Option<ColorImage>> {
    let mut offset = 0;
    let mut best: Option<(u32, ColorImage)> = None;
    while offset + 2 <= values.len() {
        let width = values[offset];
        let height = values[offset + 1];
        offset += 2;
        let count = (width as usize).saturating_mul(height as usize);
        if width == 0 || height == 0 || offset + count > values.len() {
            break;
        }
        let pixels = &values[offset..offset + count];
        offset += count;
        let score = width.abs_diff(48);
        if best
            .as_ref()
            .map(|(best_score, _)| score < *best_score)
            .unwrap_or(true)
        {
            best = Some((score, to_image(width, height, pixels)));
        }
    }
    Ok(best.map(|(_, image)| image))
}

fn to_image(width: u32, height: u32, pixels: &[u32]) -> ColorImage {
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        let alpha = ((pixel >> 24) & 0xff) as u8;
        let red = ((pixel >> 16) & 0xff) as u8;
        let green = ((pixel >> 8) & 0xff) as u8;
        let blue = (pixel & 0xff) as u8;
        rgba.extend_from_slice(&[red, green, blue, alpha]);
    }
    ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba)
}

pub fn fallback_color(title: &str) -> Color32 {
    let hash = title.bytes().fold(0u32, |acc, byte| {
        acc.wrapping_mul(33).wrapping_add(byte as u32)
    });
    Color32::from_rgb(
        55 + (hash % 75) as u8,
        65 + ((hash >> 8) % 65) as u8,
        80 + ((hash >> 16) % 65) as u8,
    )
}
