//! Pure `no_std` graphical pixel-window (`Kind::Pixels`) messenger layout, glyph/card rasterizer,
//! hit-testing, and keyboard/pointer state machine for `msg --gui` (`950-COM-0019`;
//! Stage 4 of `issues/950-our-own-micro-messenger.md`).
//!
//! Security & rendering invariants:
//! - `#![forbid(unsafe_code)]`: all drawing writes strictly through bounds-checked `&mut [u32]` slices.
//! - Untrusted peer names, message bodies, and filenames are sanitized through `sanitize_gui_text` /
//!   `sanitize_gui_filename` + `font_clean` and rendered purely as glyph data (`MC-11.5`).
//! - Semantic E2EE trust state (`Tofu`, `Verified` with safety number, or crimson `KeyChanged` pill +
//!   full-width warning banner) is always shown accurately (`MC-12.3`).
//! - All `8x16` MIND Mono 16 characters are placed on exact `(col * 8, row * 16)` cell coordinates
//!   with two-colour `(fg, bg)` glyph interiors while card chrome, borders, pills, and accent bars
//!   wrap cleanly outside glyph interiors.

#![forbid(unsafe_code)]

use crate::abi::POINTER_LEFT;
use crate::font16;
use crate::keys::{Code, Key};
use crate::ui::{font_clean, ChatAction, ChatMessage, ConvEntry, DeliveryMark};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub const NARROW_THRESHOLD_PX: usize = 480;
const COMPOSE_MAX_BYTES: usize = 4096;
const PROMPT_MAX_CHARS: usize = 128;

pub mod palette {
    pub const BG_APP: u32 = 0x0011_1622;
    pub const BG_SIDEBAR: u32 = 0x0016_1D2B;
    pub const BG_SIDEBAR_HEADER: u32 = 0x001C_2638;
    pub const BG_SIDEBAR_ROW_IDLE: u32 = 0x001A_2232;
    pub const BG_SIDEBAR_ROW_ACTIVE: u32 = 0x0024_3652;
    pub const ACCENT_PRIMARY: u32 = 0x004C_9AFF;
    pub const ACCENT_INCOMING: u32 = 0x0038_BDF8;

    pub const BADGE_UNREAD_BG: u32 = 0x002B_7FFF;
    pub const BADGE_UNREAD_FG: u32 = 0x00FF_FFFF;

    pub const BG_CHAT_HEADER: u32 = 0x001A_2333;
    pub const BG_SUB_BAR: u32 = 0x0015_1E2D;

    pub const TRUST_TOFU_BG: u32 = 0x002A_3950;
    pub const TRUST_TOFU_FG: u32 = 0x009C_C4FF;
    pub const TRUST_VERIFIED_BG: u32 = 0x0014_452F;
    pub const TRUST_VERIFIED_FG: u32 = 0x007E_F2B1;
    pub const TRUST_CHANGED_BG: u32 = 0x007A_1622;
    pub const TRUST_CHANGED_FG: u32 = 0x00FF_D6DB;

    pub const BUBBLE_IN_BG: u32 = 0x001E_293B;
    pub const BUBBLE_IN_BORDER: u32 = 0x0033_4460;
    pub const BUBBLE_OUT_BG: u32 = 0x0019_3B58;
    pub const BUBBLE_OUT_BORDER: u32 = 0x002D_6596;
    pub const BUBBLE_SEARCH_BG: u32 = 0x003A_3018;
    pub const BUBBLE_SEARCH_BORDER: u32 = 0x00F5_B942;

    pub const FILE_CARD_BG: u32 = 0x0013_2235;
    pub const FILE_CARD_BORDER: u32 = 0x0045_78A8;
    pub const BTN_SAVE_BG: u32 = 0x0023_5380;
    pub const BTN_SAVE_FG: u32 = 0x00E8_F3FF;

    pub const BTN_CHROME_BG: u32 = 0x0026_3449;
    pub const BTN_CHROME_FG: u32 = 0x00D8_E4F2;

    pub const BG_COMPOSE_PANEL: u32 = 0x0016_1E2E;
    pub const BG_INPUT_BOX: u32 = 0x000D_131F;
    pub const BTN_SEND_BG: u32 = 0x001F_6FEB;
    pub const BTN_SEND_DISABLED_BG: u32 = 0x0028_3244;
    pub const BTN_SEND_FG: u32 = 0x00FF_FFFF;

    pub const BG_STATUS_BAR: u32 = 0x000E_1420;
    pub const FG_PRIMARY: u32 = 0x00E6_EDF3;
    pub const FG_MUTED: u32 = 0x008B_9BB0;
    pub const FG_SENDER_IN: u32 = 0x007D_D3FC;
    pub const FG_SENDER_OUT: u32 = 0x00A5_D6FF;
    pub const FG_MARK_DELIVERED: u32 = 0x0079_C0FF;
    pub const FG_MARK_READ: u32 = 0x0056_D364;
    pub const DIVIDER: u32 = 0x0028_344A;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PxRect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl PxRect {
    pub const fn new(x: usize, y: usize, w: usize, h: usize) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> usize {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(self) -> usize {
        self.y.saturating_add(self.h)
    }

    pub fn contains(self, px: usize, py: usize) -> bool {
        self.w > 0 && self.h > 0 && px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiTrustState {
    Tofu,
    Verified,
    KeyChanged,
}

impl GuiTrustState {
    pub fn from_badge(security_badge: &str) -> Self {
        if security_badge.contains("KEY CHANGED") {
            Self::KeyChanged
        } else if security_badge.contains("verified") {
            Self::Verified
        } else {
            Self::Tofu
        }
    }

    pub fn pill_colors(self) -> (u32, u32) {
        match self {
            Self::Tofu => (palette::TRUST_TOFU_BG, palette::TRUST_TOFU_FG),
            Self::Verified => (palette::TRUST_VERIFIED_BG, palette::TRUST_VERIFIED_FG),
            Self::KeyChanged => (palette::TRUST_CHANGED_BG, palette::TRUST_CHANGED_FG),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiFocus {
    Sidebar,
    Compose,
    Search,
    OpenPeer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NarrowPane {
    Chats,
    Conversation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentHit {
    pub msg_seq: u64,
    pub file_id: String,
    pub dest_path: String,
    pub label: String,
    pub card_rect: PxRect,
    pub save_btn_rect: PxRect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BubbleHit {
    pub msg_seq: u64,
    pub outgoing: bool,
    pub search_hit: bool,
    pub rect: PxRect,
    pub attachments: Vec<AttachmentHit>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuiLayout {
    pub width: usize,
    pub height: usize,
    pub narrow_mode: bool,
    pub narrow_pane: Option<NarrowPane>,
    pub sidebar_rect: PxRect,
    pub open_btn_rect: PxRect,
    pub conv_row_rects: Vec<(usize, PxRect)>,
    pub back_btn_rect: Option<PxRect>,
    pub chat_header_rect: PxRect,
    pub trust_badge_rect: PxRect,
    pub search_btn_rect: PxRect,
    pub refresh_btn_rect: PxRect,
    pub warning_banner_rect: Option<PxRect>,
    pub safety_banner_rect: Option<PxRect>,
    pub search_bar_rect: Option<PxRect>,
    pub search_prev_rect: Option<PxRect>,
    pub search_next_rect: Option<PxRect>,
    pub search_clear_rect: Option<PxRect>,
    pub open_bar_rect: Option<PxRect>,
    pub open_confirm_rect: Option<PxRect>,
    pub open_cancel_rect: Option<PxRect>,
    pub messages_rect: PxRect,
    pub bubble_rects: Vec<BubbleHit>,
    pub compose_box_rect: PxRect,
    pub send_btn_rect: PxRect,
    pub status_bar_rect: PxRect,
}

/// Sanitizes untrusted text for pixel glyph display: neutralizes C0/DEL/C1 controls (except `\n`),
/// explicit Unicode bidi overrides/isolates (`U+202A..=U+202E`, `U+2066..=U+2069`, `U+200E`, `U+200F`,
/// `U+061C`), and converts any code point absent from MIND Mono 16 to `<U+XXXX>` (`MC-11.5`).
pub fn sanitize_gui_text(input: &str) -> String {
    let mut pre = String::with_capacity(input.len());
    for ch in input.chars() {
        let code = ch as u32;
        if ch == '\n' {
            pre.push('\n');
        } else if ch == '\t' {
            pre.push(' ');
        } else if (0x202A..=0x202E).contains(&code)
            || (0x2066..=0x2069).contains(&code)
            || matches!(code, 0x200E | 0x200F | 0x061C)
        {
            pre.push_str(&format!("<U+{code:04X}>"));
        } else if code < 0x20 || (0x7F..=0x9F).contains(&code) {
            pre.push('?');
        } else {
            pre.push(ch);
        }
    }
    font_clean(&pre)
}

/// Sanitizes an untrusted filename into a safe single-component basename for `downloads/<seq>_<name>` (`MC-11.5`).
pub fn sanitize_gui_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let mut clean = String::with_capacity(base.len().min(96));
    for ch in base.chars() {
        let code = ch as u32;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            clean.push(ch);
        } else if code > 0x20 && code < 0x7F && !matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            clean.push('_');
        }
        if clean.len() >= 96 {
            break;
        }
    }
    while clean.contains("..") {
        clean = clean.replace("..", "_");
    }
    let trimmed = clean.trim_matches('.').trim_matches('_');
    if trimmed.is_empty() {
        String::from("attachment.bin")
    } else {
        String::from(trimmed)
    }
}

struct FrameCanvas<'a> {
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
}

impl<'a> FrameCanvas<'a> {
    fn new(pixels: &'a mut [u32], width: usize, height: usize) -> Option<Self> {
        let needed = width.checked_mul(height)?;
        if pixels.len() < needed {
            return None;
        }
        Some(Self {
            pixels: &mut pixels[..needed],
            width,
            height,
        })
    }

    fn clear(&mut self, color: u32) {
        self.pixels.fill(color);
    }

    fn set_px(&mut self, x: usize, y: usize, color: u32) {
        if x < self.width && y < self.height {
            if let Some(slot) = self.pixels.get_mut(y * self.width + x) {
                *slot = color;
            }
        }
    }

    fn fill_rect(&mut self, rect: PxRect, color: u32) {
        if self.width == 0 || self.height == 0 || rect.w == 0 || rect.h == 0 {
            return;
        }
        let x0 = rect.x.min(self.width);
        let x1 = rect.right().min(self.width);
        let y0 = rect.y.min(self.height);
        let y1 = rect.bottom().min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for y in y0..y1 {
            let row_start = y * self.width;
            if let Some(slice) = self.pixels.get_mut(row_start + x0..row_start + x1) {
                slice.fill(color);
            }
        }
    }

    /// Draws a rounded-corner card with a 1px border; `outer_bg` bevels the 4 corner pixels cleanly.
    fn draw_rounded_card(&mut self, rect: PxRect, fill: u32, border: u32, outer_bg: u32) {
        if rect.w < 2 || rect.h < 2 {
            self.fill_rect(rect, fill);
            return;
        }
        self.fill_rect(rect, fill);
        self.fill_rect(PxRect::new(rect.x, rect.y, rect.w, 1), border);
        self.fill_rect(PxRect::new(rect.x, rect.bottom() - 1, rect.w, 1), border);
        self.fill_rect(PxRect::new(rect.x, rect.y, 1, rect.h), border);
        self.fill_rect(PxRect::new(rect.right() - 1, rect.y, 1, rect.h), border);
        if rect.w >= 4 && rect.h >= 4 {
            let r = rect.right() - 1;
            let b = rect.bottom() - 1;
            self.set_px(rect.x, rect.y, outer_bg);
            self.set_px(r, rect.y, outer_bg);
            self.set_px(rect.x, b, outer_bg);
            self.set_px(r, b, outer_bg);
            self.set_px(rect.x + 1, rect.y + 1, border);
            self.set_px(r - 1, rect.y + 1, border);
            self.set_px(rect.x + 1, b - 1, border);
            self.set_px(r - 1, b - 1, border);
        }
    }

    fn draw_pill(&mut self, col: usize, row: usize, cols: usize, bg: u32, outer_bg: u32) -> PxRect {
        let tx = col * 8;
        let ty = row * 16;
        let px = tx.saturating_sub(3);
        let py = ty.saturating_sub(2);
        let pw = cols * 8 + (tx - px) + 3;
        let ph = 16 + (ty - py) + 2;
        let rect = PxRect::new(px, py, pw, ph);
        self.fill_rect(rect, bg);
        if rect.w >= 4 && rect.h >= 4 {
            let r = rect.right() - 1;
            let b = rect.bottom() - 1;
            self.set_px(rect.x, rect.y, outer_bg);
            self.set_px(r, rect.y, outer_bg);
            self.set_px(rect.x, b, outer_bg);
            self.set_px(r, b, outer_bg);
        }
        rect
    }

    fn draw_glyph16(&mut self, x: usize, y: usize, ch: char, fg: u32, bg: u32) {
        if x + 8 > self.width || y + 16 > self.height {
            return;
        }
        let rows = font16::glyph(ch);
        for (r, &bits) in rows.iter().enumerate() {
            let row_off = (y + r) * self.width + x;
            if let Some(dst) = self.pixels.get_mut(row_off..row_off + 8) {
                for (c, slot) in dst.iter_mut().enumerate() {
                    *slot = if bits & (0x80 >> c) != 0 { fg } else { bg };
                }
            }
        }
    }

    /// Draws up to `max_cols` characters at exact cell `(col * 8, row * 16)`, filling `max_cols` cells' background
    /// when `pad_to_max` is true so every `8x16` glyph box has strictly two colours `(fg, bg)`.
    fn draw_cells(
        &mut self,
        col: usize,
        row: usize,
        text: &str,
        max_cols: usize,
        fg: u32,
        bg: u32,
        pad_to_max: bool,
    ) -> usize {
        if max_cols == 0 {
            return 0;
        }
        let y = row * 16;
        if y + 16 > self.height {
            return 0;
        }
        let total_chars = text.chars().count();
        let mut drawn = 0usize;
        if total_chars <= max_cols {
            for ch in text.chars() {
                let x = (col + drawn) * 8;
                if x + 8 > self.width {
                    break;
                }
                self.draw_glyph16(x, y, ch, fg, bg);
                drawn += 1;
            }
        } else {
            let keep = max_cols.saturating_sub(1);
            for ch in text.chars().take(keep) {
                let x = (col + drawn) * 8;
                if x + 8 > self.width {
                    break;
                }
                self.draw_glyph16(x, y, ch, fg, bg);
                drawn += 1;
            }
            let x = (col + drawn) * 8;
            if max_cols > 0 && x + 8 <= self.width {
                self.draw_glyph16(x, y, '…', fg, bg);
                drawn += 1;
            }
        }
        if pad_to_max {
            while drawn < max_cols {
                let x = (col + drawn) * 8;
                if x + 8 > self.width {
                    break;
                }
                self.draw_glyph16(x, y, ' ', fg, bg);
                drawn += 1;
            }
        }
        drawn
    }
}

#[derive(Clone, Debug)]
struct PreparedAttachment {
    file_id: String,
    dest_path: String,
    card_tag: String,
}

#[derive(Clone, Debug)]
struct PreparedBubble {
    seq: u64,
    outgoing: bool,
    sender_clean: String,
    time_clean: String,
    mark: DeliveryMark,
    body_lines: Vec<String>,
    attachments: Vec<PreparedAttachment>,
    bubble_cols: usize,
    total_rows: usize,
    search_hit: bool,
}

pub struct MsgGui {
    pub self_account: String,
    pub account_label: String,
    pub security_badge: String,
    pub safety_number: Option<String>,
    pub show_full_safety: bool,
    pub conversations: Vec<ConvEntry>,
    pub selected_conv: usize,
    pub list_scroll: usize,
    pub messages: Vec<ChatMessage>,
    pub scroll_from_bottom: usize,
    pub viewport_rows: usize,
    pub focus: GuiFocus,
    pub narrow_pane: NarrowPane,
    pub compose: String,
    pub search_query: String,
    pub search_hits: Vec<u64>,
    pub search_cursor: usize,
    pub open_peer_input: String,
    pub status: String,
    last_buttons: u8,
    last_layout: GuiLayout,
}

impl MsgGui {
    pub fn new(self_account: String, account_label: String, security_badge: String) -> Self {
        Self {
            self_account,
            account_label,
            security_badge,
            safety_number: None,
            show_full_safety: false,
            conversations: Vec::new(),
            selected_conv: 0,
            list_scroll: 0,
            messages: Vec::new(),
            scroll_from_bottom: 0,
            viewport_rows: 12,
            focus: GuiFocus::Sidebar,
            narrow_pane: NarrowPane::Chats,
            compose: String::new(),
            search_query: String::new(),
            search_hits: Vec::new(),
            search_cursor: 0,
            open_peer_input: String::new(),
            status: String::from("Ready"),
            last_buttons: 0,
            last_layout: GuiLayout::default(),
        }
    }

    pub fn trust_state(&self) -> GuiTrustState {
        GuiTrustState::from_badge(&self.security_badge)
    }

    pub fn wants_text(&self) -> bool {
        matches!(self.focus, GuiFocus::Compose | GuiFocus::Search | GuiFocus::OpenPeer)
    }

    pub fn layout(&self) -> &GuiLayout {
        &self.last_layout
    }

    pub fn active_target(&self) -> Option<&str> {
        self.conversations
            .get(self.selected_conv)
            .map(|c| c.target.as_str())
    }

    pub fn active_label(&self) -> Option<&str> {
        self.conversations
            .get(self.selected_conv)
            .map(ConvEntry::display_label)
    }

    pub fn total_unread(&self) -> usize {
        self.conversations.iter().map(|c| c.unread).sum()
    }

    pub fn set_conversations(&mut self, list: Vec<ConvEntry>, keep_target: Option<&str>) {
        self.conversations = list;
        if let Some(t) = keep_target {
            if let Some(pos) = self.conversations.iter().position(|c| c.target == t) {
                self.selected_conv = pos;
            }
        }
        if self.selected_conv >= self.conversations.len() {
            self.selected_conv = self.conversations.len().saturating_sub(1);
        }
    }

    pub fn set_messages(&mut self, msgs: Vec<ChatMessage>, pin_to_bottom: bool) {
        self.messages = msgs;
        if pin_to_bottom {
            self.scroll_from_bottom = 0;
        }
        self.recompute_search_hits();
    }

    pub fn set_security(&mut self, badge: String, safety_number: Option<String>) {
        if self.security_badge != badge {
            self.security_badge = badge;
        }
        self.safety_number = safety_number;
    }

    fn extract_body_and_attachments(&self, m: &ChatMessage) -> (String, Vec<PreparedAttachment>) {
        let mut raw_body = m.text.as_str();
        let mut extracted_tag: Option<&str> = None;
        if !m.media.is_empty() && raw_body.starts_with("[file ") {
            if let Some(end_idx) = raw_body.find(", E2EE]") {
                let tag_end = end_idx + ", E2EE]".len();
                extracted_tag = Some(&raw_body[..tag_end]);
                raw_body = raw_body[tag_end..].trim_start();
            }
        }
        let mut atts = Vec::with_capacity(m.media.len());
        for (idx, med) in m.media.iter().enumerate() {
            let safe_name = sanitize_gui_filename(&med.default_name);
            let card_tag = if !med.tag.is_empty() {
                sanitize_gui_text(&med.tag)
            } else if idx == 0 {
                if let Some(t) = extracted_tag {
                    sanitize_gui_text(t)
                } else {
                    format!("[file {safe_name}, E2EE]")
                }
            } else {
                format!("[file {safe_name}, E2EE]")
            };
            let file_id = if med.file_id.is_empty() {
                format!("{}", m.seq)
            } else {
                med.file_id.clone()
            };
            atts.push(PreparedAttachment {
                file_id,
                dest_path: format!("downloads/{}_{}", m.seq, safe_name),
                card_tag,
            });
        }
        (sanitize_gui_text(raw_body), atts)
    }

    fn message_matches_query(&self, m: &ChatMessage, needle_lower: &str) -> bool {
        if needle_lower.is_empty() {
            return false;
        }
        let (clean_body, atts) = self.extract_body_and_attachments(m);
        if clean_body.to_ascii_lowercase().contains(needle_lower)
            || sanitize_gui_text(&m.sender).to_ascii_lowercase().contains(needle_lower)
        {
            return true;
        }
        atts.iter()
            .any(|a| a.card_tag.to_ascii_lowercase().contains(needle_lower))
    }

    fn recompute_search_hits(&mut self) {
        self.search_hits.clear();
        let trimmed = self.search_query.trim();
        if trimmed.is_empty() {
            self.search_cursor = 0;
            return;
        }
        let needle = trimmed.to_ascii_lowercase();
        for m in &self.messages {
            if self.message_matches_query(m, &needle) {
                self.search_hits.push(m.seq);
            }
        }
        if self.search_cursor >= self.search_hits.len() {
            self.search_cursor = self.search_hits.len().saturating_sub(1);
        }
    }

    fn prepare_bubbles(&self, pane_cols: usize) -> Vec<PreparedBubble> {
        let max_bubble_cols = pane_cols.saturating_sub(6).clamp(14, 76);
        let inner_wrap = max_bubble_cols.saturating_sub(2).max(10);
        let needle = self.search_query.trim().to_ascii_lowercase();
        let mut out = Vec::with_capacity(self.messages.len());

        for m in &self.messages {
            let outgoing = m.sender == self.self_account;
            let sender_clean = sanitize_gui_text(&m.sender);
            let time_clean = sanitize_gui_text(&m.time_hm);
            let (clean_body, attachments) = self.extract_body_and_attachments(m);

            let mut body_lines = Vec::new();
            if !clean_body.is_empty() {
                for para in clean_body.split('\n') {
                    for line in wrap_words(para, inner_wrap) {
                        body_lines.push(line);
                    }
                }
            }

            let mark_cols = if outgoing {
                m.mark.suffix().chars().count()
            } else {
                0
            };
            let header_base = format!("#{} {} {}", m.seq, sender_clean, time_clean);
            let mut widest = header_base.chars().count() + mark_cols;
            for bl in &body_lines {
                widest = widest.max(bl.chars().count());
            }
            for att in &attachments {
                // Card tag + "  Save " button (7 cols)
                widest = widest.max(att.card_tag.chars().count() + 8);
            }
            let bubble_cols = (widest + 2).clamp(14, max_bubble_cols);
            // 1 header row + body rows + attachment rows (each preceded by no overlap since card fill stays inside row)
            let content_rows = 1 + body_lines.len() + attachments.len();
            let search_hit = !needle.is_empty() && self.message_matches_query(m, &needle);

            out.push(PreparedBubble {
                seq: m.seq,
                outgoing,
                sender_clean,
                time_clean,
                mark: if outgoing { m.mark } else { DeliveryMark::None },
                body_lines,
                attachments,
                bubble_cols,
                total_rows: content_rows,
                search_hit,
            });
        }
        out
    }

    fn jump_to_message_seq(&mut self, target_seq: u64) {
        let pane_cols = if self.last_layout.narrow_mode {
            (self.last_layout.width / 8).max(20)
        } else {
            (self.last_layout.messages_rect.w / 8).max(20)
        };
        let bubbles = self.prepare_bubbles(pane_cols);
        let mut total_rows = 0usize;
        let mut target_start = None;
        for b in &bubbles {
            if b.seq == target_seq {
                target_start = Some(total_rows);
            }
            total_rows += b.total_rows + 1;
        }
        let total_rows = total_rows.saturating_sub(1);
        let Some(line_idx) = target_start else {
            return;
        };
        let vh = self.viewport_rows.max(1);
        let max_top = total_rows.saturating_sub(vh);
        let desired_top = line_idx.saturating_sub(vh / 3).min(max_top);
        self.scroll_from_bottom = max_top.saturating_sub(desired_top);
    }

    fn apply_search_update(&mut self) {
        self.recompute_search_hits();
        let q = String::from(self.search_query.trim());
        if q.is_empty() {
            self.status = String::from("Search cleared");
        } else if self.search_hits.is_empty() {
            self.status = format!("No match for '{q}'");
        } else {
            self.search_cursor = self.search_hits.len() - 1;
            let seq = self.search_hits[self.search_cursor];
            self.jump_to_message_seq(seq);
            self.status = format!(
                "Match {}/{} for '{}' (#{seq})",
                self.search_cursor + 1,
                self.search_hits.len(),
                q
            );
        }
    }

    pub fn step_search(&mut self, older: bool) {
        self.recompute_search_hits();
        let q = String::from(self.search_query.trim());
        if q.is_empty() || self.search_hits.is_empty() {
            if !q.is_empty() {
                self.status = format!("No match for '{q}'");
            }
            return;
        }
        if older {
            if self.search_cursor == 0 {
                self.search_cursor = self.search_hits.len() - 1;
            } else {
                self.search_cursor -= 1;
            }
        } else {
            self.search_cursor = (self.search_cursor + 1) % self.search_hits.len();
        }
        let seq = self.search_hits[self.search_cursor];
        self.jump_to_message_seq(seq);
        self.status = format!(
            "Match {}/{} for '{}' (#{seq})",
            self.search_cursor + 1,
            self.search_hits.len(),
            q
        );
    }

    fn submit_compose(&mut self) -> ChatAction {
        if self.compose.trim().is_empty() {
            return ChatAction::None;
        }
        let text = core::mem::take(&mut self.compose);
        let trimmed = text.trim();
        if let Some(rest) = trimmed.strip_prefix("/send ") {
            let rest = rest.trim();
            if !rest.is_empty() {
                let (path, caption) = match rest.split_once(char::is_whitespace) {
                    Some((p, c)) => {
                        let ct = c.trim();
                        (
                            String::from(p),
                            if ct.is_empty() { None } else { Some(String::from(ct)) },
                        )
                    }
                    None => (String::from(rest), None),
                };
                return ChatAction::SendDocument { path, caption };
            }
        }
        ChatAction::Send(text)
    }

    fn pick_download_action(&mut self) -> ChatAction {
        let preferred_seq = if !self.search_hits.is_empty() {
            self.search_hits.get(self.search_cursor).copied()
        } else {
            None
        };
        let picked = preferred_seq
            .and_then(|seq| {
                self.messages.iter().find(|m| m.seq == seq).and_then(|m| {
                    let (_, atts) = self.extract_body_and_attachments(m);
                    atts.into_iter().last()
                })
            })
            .or_else(|| {
                self.messages.iter().rev().find_map(|m| {
                    let (_, atts) = self.extract_body_and_attachments(m);
                    atts.into_iter().last()
                })
            });
        if let Some(att) = picked {
            ChatAction::DownloadFile {
                file_id: att.file_id,
                dest_path: att.dest_path,
            }
        } else {
            self.status = String::from("No E2EE file attachment in current conversation");
            ChatAction::None
        }
    }

    pub fn key(&mut self, key: Key) -> ChatAction {
        if key.is_ctrl('q') {
            return ChatAction::Quit;
        }
        if key.is_ctrl('f') {
            self.focus = GuiFocus::Search;
            if self.last_layout.narrow_mode {
                self.narrow_pane = NarrowPane::Conversation;
            }
            return ChatAction::None;
        }
        if key.is_ctrl('o') {
            self.focus = GuiFocus::OpenPeer;
            self.open_peer_input.clear();
            return ChatAction::None;
        }
        if key.is_ctrl('r') {
            return ChatAction::Refresh;
        }

        match self.focus {
            GuiFocus::Search => self.key_search(key),
            GuiFocus::OpenPeer => self.key_open_peer(key),
            GuiFocus::Compose => self.key_compose(key),
            GuiFocus::Sidebar => self.key_sidebar(key),
        }
    }

    fn key_search(&mut self, key: Key) -> ChatAction {
        match key.code() {
            Code::Esc => {
                self.search_query.clear();
                self.search_hits.clear();
                self.focus = GuiFocus::Sidebar;
                self.status = String::from("Search closed");
            }
            Code::Enter => {
                self.apply_search_update();
                self.focus = GuiFocus::Sidebar;
            }
            Code::Up => self.step_search(true),
            Code::Down => self.step_search(false),
            Code::Backspace => {
                self.search_query.pop();
                self.apply_search_update();
            }
            _ => {
                if let Some(ch) = key.text() {
                    if !ch.is_control() && self.search_query.chars().count() < PROMPT_MAX_CHARS {
                        self.search_query.push(ch);
                        self.apply_search_update();
                    }
                }
            }
        }
        ChatAction::None
    }

    fn key_open_peer(&mut self, key: Key) -> ChatAction {
        match key.code() {
            Code::Esc => {
                self.open_peer_input.clear();
                self.focus = GuiFocus::Sidebar;
                self.status = String::from("Cancelled");
                ChatAction::None
            }
            Code::Enter => {
                let target = String::from(self.open_peer_input.trim());
                self.open_peer_input.clear();
                if target.is_empty() {
                    self.focus = GuiFocus::Sidebar;
                    ChatAction::None
                } else {
                    self.focus = GuiFocus::Compose;
                    self.narrow_pane = NarrowPane::Conversation;
                    ChatAction::OpenConversation(target)
                }
            }
            Code::Backspace => {
                self.open_peer_input.pop();
                ChatAction::None
            }
            _ => {
                if let Some(ch) = key.text() {
                    if !ch.is_control() && self.open_peer_input.chars().count() < PROMPT_MAX_CHARS {
                        self.open_peer_input.push(ch);
                    }
                }
                ChatAction::None
            }
        }
    }

    fn key_compose(&mut self, key: Key) -> ChatAction {
        if (key.code() == Code::Enter && key.shift()) || key.is_ctrl('n') {
            if self.compose.len() < COMPOSE_MAX_BYTES {
                self.compose.push('\n');
            } else {
                self.status = format!("{COMPOSE_MAX_BYTES}-byte message limit reached");
            }
            return ChatAction::None;
        }
        match key.code() {
            Code::Esc | Code::Tab => {
                self.focus = GuiFocus::Sidebar;
                ChatAction::None
            }
            Code::Enter => self.submit_compose(),
            Code::Backspace => {
                self.compose.pop();
                ChatAction::None
            }
            Code::PageUp => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(self.viewport_rows.max(1));
                ChatAction::None
            }
            Code::PageDown => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(self.viewport_rows.max(1));
                ChatAction::None
            }
            Code::Up if key.ctrl() || !self.compose.contains('\n') => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(1);
                ChatAction::None
            }
            Code::Down if key.ctrl() || !self.compose.contains('\n') => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(1);
                ChatAction::None
            }
            _ => {
                if let Some(ch) = key.text() {
                    if self.compose.len() + ch.len_utf8() <= COMPOSE_MAX_BYTES {
                        self.compose.push(ch);
                    } else {
                        self.status = format!("{COMPOSE_MAX_BYTES}-byte message limit reached");
                    }
                }
                ChatAction::None
            }
        }
    }

    fn key_sidebar(&mut self, key: Key) -> ChatAction {
        match key.code() {
            Code::Up => {
                if self.selected_conv > 0 {
                    self.selected_conv -= 1;
                    self.scroll_from_bottom = 0;
                    return ChatAction::SelectConversation(self.selected_conv);
                }
                ChatAction::None
            }
            Code::Down => {
                if self.selected_conv + 1 < self.conversations.len() {
                    self.selected_conv += 1;
                    self.scroll_from_bottom = 0;
                    return ChatAction::SelectConversation(self.selected_conv);
                }
                ChatAction::None
            }
            Code::Right if self.last_layout.narrow_mode && self.narrow_pane == NarrowPane::Chats => {
                self.narrow_pane = NarrowPane::Conversation;
                ChatAction::None
            }
            Code::Left if self.last_layout.narrow_mode && self.narrow_pane == NarrowPane::Conversation => {
                self.narrow_pane = NarrowPane::Chats;
                ChatAction::None
            }
            Code::Enter | Code::Tab => {
                if self.last_layout.narrow_mode && self.narrow_pane == NarrowPane::Chats {
                    self.narrow_pane = NarrowPane::Conversation;
                }
                self.focus = GuiFocus::Compose;
                ChatAction::None
            }
            Code::PageUp => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(self.viewport_rows.max(1));
                ChatAction::None
            }
            Code::PageDown => {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub(self.viewport_rows.max(1));
                ChatAction::None
            }
            Code::End => {
                self.scroll_from_bottom = 0;
                ChatAction::None
            }
            Code::Esc => {
                if self.last_layout.narrow_mode && self.narrow_pane == NarrowPane::Conversation {
                    self.narrow_pane = NarrowPane::Chats;
                    ChatAction::None
                } else {
                    ChatAction::Quit
                }
            }
            _ => match key.latin() {
                Some('q') => ChatAction::Quit,
                Some('/') => {
                    self.focus = GuiFocus::Search;
                    if self.last_layout.narrow_mode {
                        self.narrow_pane = NarrowPane::Conversation;
                    }
                    ChatAction::None
                }
                Some('n') => {
                    self.step_search(true);
                    ChatAction::None
                }
                Some('N') => {
                    self.step_search(false);
                    ChatAction::None
                }
                Some('o') => {
                    self.focus = GuiFocus::OpenPeer;
                    self.open_peer_input.clear();
                    ChatAction::None
                }
                Some('d') => self.pick_download_action(),
                Some('s') => {
                    self.show_full_safety = !self.show_full_safety;
                    ChatAction::None
                }
                Some('r') => ChatAction::Refresh,
                Some('k') => {
                    if self.selected_conv > 0 {
                        self.selected_conv -= 1;
                        self.scroll_from_bottom = 0;
                        return ChatAction::SelectConversation(self.selected_conv);
                    }
                    ChatAction::None
                }
                Some('j') => {
                    if self.selected_conv + 1 < self.conversations.len() {
                        self.selected_conv += 1;
                        self.scroll_from_bottom = 0;
                        return ChatAction::SelectConversation(self.selected_conv);
                    }
                    ChatAction::None
                }
                _ => ChatAction::None,
            },
        }
    }

    /// Handles an absolute pixel pointer event `(buttons, x, y, wheel)` inside the window.
    /// Returns `(changed_ui_state, ChatAction)`.
    pub fn pointer(&mut self, buttons: u8, x: usize, y: usize, wheel: i32) -> (bool, ChatAction) {
        let left_pressed = (buttons & POINTER_LEFT != 0) && (self.last_buttons & POINTER_LEFT == 0);
        self.last_buttons = buttons;

        if wheel != 0 {
            let in_sidebar = self.last_layout.sidebar_rect.contains(x, y);
            if in_sidebar {
                if wheel < 0 {
                    self.list_scroll = self.list_scroll.saturating_sub((-wheel) as usize);
                } else {
                    let max_s = self.conversations.len().saturating_sub(1);
                    self.list_scroll = (self.list_scroll + wheel as usize).min(max_s);
                }
            } else if wheel < 0 {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_add(((-wheel) as usize) * 2);
            } else {
                self.scroll_from_bottom = self.scroll_from_bottom.saturating_sub((wheel as usize) * 2);
            }
            return (true, ChatAction::None);
        }

        if !left_pressed {
            return (false, ChatAction::None);
        }

        if let Some(back_rect) = self.last_layout.back_btn_rect {
            if back_rect.contains(x, y) {
                self.narrow_pane = NarrowPane::Chats;
                self.focus = GuiFocus::Sidebar;
                return (true, ChatAction::None);
            }
        }

        if self.last_layout.open_btn_rect.contains(x, y) {
            self.focus = GuiFocus::OpenPeer;
            self.open_peer_input.clear();
            return (true, ChatAction::None);
        }

        if let Some(confirm) = self.last_layout.open_confirm_rect {
            if confirm.contains(x, y) {
                let target = String::from(self.open_peer_input.trim());
                self.open_peer_input.clear();
                if target.is_empty() {
                    self.focus = GuiFocus::Sidebar;
                    return (true, ChatAction::None);
                }
                self.focus = GuiFocus::Compose;
                self.narrow_pane = NarrowPane::Conversation;
                return (true, ChatAction::OpenConversation(target));
            }
        }
        if let Some(cancel) = self.last_layout.open_cancel_rect {
            if cancel.contains(x, y) {
                self.open_peer_input.clear();
                self.focus = GuiFocus::Sidebar;
                return (true, ChatAction::None);
            }
        }

        for &(idx, rect) in &self.last_layout.conv_row_rects {
            if rect.contains(x, y) {
                self.selected_conv = idx;
                self.scroll_from_bottom = 0;
                if self.last_layout.narrow_mode {
                    self.narrow_pane = NarrowPane::Conversation;
                }
                self.focus = GuiFocus::Sidebar;
                return (true, ChatAction::SelectConversation(idx));
            }
        }

        if self.last_layout.trust_badge_rect.contains(x, y) {
            self.show_full_safety = !self.show_full_safety;
            return (true, ChatAction::None);
        }

        if self.last_layout.search_btn_rect.contains(x, y) {
            if self.focus == GuiFocus::Search {
                self.focus = GuiFocus::Sidebar;
            } else {
                self.focus = GuiFocus::Search;
            }
            return (true, ChatAction::None);
        }

        if self.last_layout.refresh_btn_rect.contains(x, y) {
            return (true, ChatAction::Refresh);
        }

        if let Some(prev_r) = self.last_layout.search_prev_rect {
            if prev_r.contains(x, y) {
                self.step_search(true);
                return (true, ChatAction::None);
            }
        }
        if let Some(next_r) = self.last_layout.search_next_rect {
            if next_r.contains(x, y) {
                self.step_search(false);
                return (true, ChatAction::None);
            }
        }
        if let Some(clear_r) = self.last_layout.search_clear_rect {
            if clear_r.contains(x, y) {
                self.search_query.clear();
                self.search_hits.clear();
                self.focus = GuiFocus::Sidebar;
                self.status = String::from("Search cleared");
                return (true, ChatAction::None);
            }
        }
        if let Some(sbar_r) = self.last_layout.search_bar_rect {
            if sbar_r.contains(x, y) {
                self.focus = GuiFocus::Search;
                return (true, ChatAction::None);
            }
        }

        for b in &self.last_layout.bubble_rects {
            for att in &b.attachments {
                if att.save_btn_rect.contains(x, y) || att.card_rect.contains(x, y) {
                    return (
                        true,
                        ChatAction::DownloadFile {
                            file_id: att.file_id.clone(),
                            dest_path: att.dest_path.clone(),
                        },
                    );
                }
            }
        }

        if self.last_layout.send_btn_rect.contains(x, y) {
            self.focus = GuiFocus::Compose;
            let action = self.submit_compose();
            return (true, action);
        }

        if self.last_layout.compose_box_rect.contains(x, y) {
            self.focus = GuiFocus::Compose;
            return (true, ChatAction::None);
        }

        if self.last_layout.sidebar_rect.contains(x, y) {
            self.focus = GuiFocus::Sidebar;
            return (true, ChatAction::None);
        }

        (false, ChatAction::None)
    }

    /// Renders the entire `width x height` pixel window into `pixels` (`0x00RRGGBB` u32 slice)
    /// and updates `self.layout()` with exact hit rectangles.
    pub fn render(&mut self, pixels: &mut [u32], width: usize, height: usize) {
        let mut layout = GuiLayout {
            width,
            height,
            narrow_mode: width < NARROW_THRESHOLD_PX,
            narrow_pane: (width < NARROW_THRESHOLD_PX).then_some(self.narrow_pane),
            ..GuiLayout::default()
        };
        let Some(mut cv) = FrameCanvas::new(pixels, width, height) else {
            self.last_layout = layout;
            return;
        };
        cv.clear(palette::BG_APP);

        let total_cols = width / 8;
        let total_rows = height / 16;
        if total_cols < 10 || total_rows < 6 {
            if total_cols >= 3 && total_rows >= 1 {
                cv.draw_cells(0, 0, "msg", total_cols, palette::FG_PRIMARY, palette::BG_APP, false);
            }
            self.last_layout = layout;
            return;
        }

        // Bottom status strip occupies row `total_rows - 1`.
        let status_row = total_rows - 1;
        let status_top_px = (status_row * 16).saturating_sub(2);
        let status_rect = PxRect::new(0, status_top_px, width, height.saturating_sub(status_top_px));
        layout.status_bar_rect = status_rect;

        let show_sidebar = !layout.narrow_mode || self.narrow_pane == NarrowPane::Chats;
        let show_chat = !layout.narrow_mode || self.narrow_pane == NarrowPane::Conversation;

        let sidebar_cols = if !show_sidebar {
            0
        } else if layout.narrow_mode {
            total_cols
        } else {
            (total_cols * 30 / 100).clamp(20, 32).min(total_cols.saturating_sub(22))
        };
        let sidebar_w = if layout.narrow_mode && show_sidebar {
            width
        } else {
            sidebar_cols * 8
        };

        if show_sidebar && sidebar_cols > 0 {
            let sb_rect = PxRect::new(0, 0, sidebar_w, status_top_px);
            layout.sidebar_rect = sb_rect;
            cv.fill_rect(sb_rect, palette::BG_SIDEBAR);

            // Top sidebar header band (`0..42`, text on `row = 1` -> `y = 16`).
            let hdr_h = 42usize.min(status_top_px);
            cv.fill_rect(PxRect::new(0, 0, sidebar_w, hdr_h), palette::BG_SIDEBAR_HEADER);
            cv.fill_rect(PxRect::new(0, 0, sidebar_w, 3.min(hdr_h)), palette::ACCENT_PRIMARY);
            if hdr_h > 1 {
                cv.fill_rect(PxRect::new(0, hdr_h - 1, sidebar_w, 1), palette::DIVIDER);
            }

            // `[+]` open-chat button on the right of the sidebar header.
            let plus_cols = 3usize;
            let plus_col = sidebar_cols.saturating_sub(plus_cols + 1);
            if sidebar_cols >= 8 && total_rows >= 3 {
                layout.open_btn_rect = cv.draw_pill(
                    plus_col,
                    1,
                    plus_cols,
                    palette::BTN_CHROME_BG,
                    palette::BG_SIDEBAR_HEADER,
                );
                cv.draw_cells(
                    plus_col,
                    1,
                    " + ",
                    plus_cols,
                    palette::BTN_CHROME_FG,
                    palette::BTN_CHROME_BG,
                    true,
                );
                let acc_clean = format!("msg: {}", sanitize_gui_text(&self.account_label));
                let acc_room = plus_col.saturating_sub(2);
                cv.draw_cells(
                    1,
                    1,
                    &acc_clean,
                    acc_room,
                    palette::FG_PRIMARY,
                    palette::BG_SIDEBAR_HEADER,
                    false,
                );
            }

            // Open-peer bar inside sidebar when `GuiFocus::OpenPeer` is active in narrow `Chats` view.
            let mut list_first_row = 3usize;
            if self.focus == GuiFocus::OpenPeer && !show_chat && list_first_row + 2 < status_row {
                self.render_open_bar(&mut cv, &mut layout, 0, sidebar_cols, list_first_row);
                list_first_row += 2;
            }

            // Conversation cards: each item takes 2 grid rows (`32 px`), text at `row = list_first_row + i * 2`.
            let avail_rows = status_row.saturating_sub(list_first_row);
            let visible_slots = (avail_rows / 2).max(1);
            if self.selected_conv < self.list_scroll {
                self.list_scroll = self.selected_conv;
            } else if self.selected_conv >= self.list_scroll + visible_slots {
                self.list_scroll = self.selected_conv + 1 - visible_slots;
            }

            if self.conversations.is_empty() && list_first_row < status_row {
                cv.draw_cells(
                    1,
                    list_first_row,
                    "(click + or press 'o')",
                    sidebar_cols.saturating_sub(2),
                    palette::FG_MUTED,
                    palette::BG_SIDEBAR,
                    false,
                );
            } else {
                for slot in 0..visible_slots {
                    let idx = self.list_scroll + slot;
                    let Some(entry) = self.conversations.get(idx) else {
                        break;
                    };
                    let text_row = list_first_row + slot * 2;
                    if text_row >= status_row {
                        break;
                    }
                    let is_sel = idx == self.selected_conv;
                    let row_bg = if is_sel {
                        palette::BG_SIDEBAR_ROW_ACTIVE
                    } else {
                        palette::BG_SIDEBAR_ROW_IDLE
                    };
                    let row_border = if is_sel && self.focus == GuiFocus::Sidebar {
                        palette::ACCENT_PRIMARY
                    } else {
                        palette::DIVIDER
                    };
                    let card_x = 4usize;
                    let card_w = sidebar_w.saturating_sub(8);
                    let card_y = (text_row * 16).saturating_sub(4);
                    let card_h = 24usize;
                    let card_rect = PxRect::new(card_x, card_y, card_w, card_h);
                    cv.draw_rounded_card(card_rect, row_bg, row_border, palette::BG_SIDEBAR);
                    if is_sel {
                        cv.fill_rect(
                            PxRect::new(card_x + 1, card_y + 3, 3, card_h.saturating_sub(6)),
                            palette::ACCENT_PRIMARY,
                        );
                    }

                    let unread_label = if entry.unread > 99 {
                        String::from("[99+]")
                    } else if entry.unread > 0 {
                        format!("[{}]", entry.unread)
                    } else {
                        String::new()
                    };
                    let unread_cols = unread_label.chars().count();
                    let inner_right_col = sidebar_cols.saturating_sub(1);
                    let name_max = inner_right_col
                        .saturating_sub(1)
                        .saturating_sub(if unread_cols > 0 { unread_cols + 1 } else { 0 });
                    let clean_name = sanitize_gui_text(entry.display_label());
                    cv.draw_cells(1, text_row, &clean_name, name_max, palette::FG_PRIMARY, row_bg, true);

                    if unread_cols > 0 && inner_right_col >= unread_cols + 2 {
                        let badge_col = inner_right_col - unread_cols;
                        let _ = cv.draw_pill(badge_col, text_row, unread_cols, palette::BADGE_UNREAD_BG, row_bg);
                        cv.draw_cells(
                            badge_col,
                            text_row,
                            &unread_label,
                            unread_cols,
                            palette::BADGE_UNREAD_FG,
                            palette::BADGE_UNREAD_BG,
                            true,
                        );
                    }

                    layout.conv_row_rects.push((idx, card_rect));
                }
            }

            if !layout.narrow_mode && sidebar_w > 0 {
                cv.fill_rect(PxRect::new(sidebar_w - 1, 0, 1, status_top_px), palette::DIVIDER);
            }
        }

        if show_chat {
            let chat_left_col = if layout.narrow_mode { 0 } else { sidebar_cols };
            let chat_cols = total_cols.saturating_sub(chat_left_col);
            let chat_x = chat_left_col * 8;
            let chat_w = width.saturating_sub(chat_x);

            // Right pane top header (`y = 0..42`, text on `row = 1` -> `y = 16`).
            let hdr_h = 42usize.min(status_top_px);
            let hdr_rect = PxRect::new(chat_x, 0, chat_w, hdr_h);
            layout.chat_header_rect = hdr_rect;
            cv.fill_rect(hdr_rect, palette::BG_CHAT_HEADER);
            let trust = self.trust_state();
            let top_stripe = match trust {
                GuiTrustState::KeyChanged => palette::TRUST_CHANGED_BG,
                GuiTrustState::Verified => palette::TRUST_VERIFIED_BG,
                GuiTrustState::Tofu => palette::ACCENT_PRIMARY,
            };
            cv.fill_rect(PxRect::new(chat_x, 0, chat_w, 3.min(hdr_h)), top_stripe);
            if hdr_h > 1 {
                cv.fill_rect(PxRect::new(chat_x, hdr_h - 1, chat_w, 1), palette::DIVIDER);
            }

            let mut left_cursor_col = chat_left_col + 1;
            let mut right_cursor_col = chat_left_col + chat_cols.saturating_sub(1);

            // Narrow mode `[< Chats]` back button with unread indicator.
            if layout.narrow_mode && chat_cols >= 16 {
                let other_unread: usize = self
                    .conversations
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != self.selected_conv)
                    .map(|(_, c)| c.unread)
                    .sum();
                let back_text = if other_unread > 0 {
                    format!("<Chats[{}]", other_unread.min(99))
                } else {
                    String::from("< Chats")
                };
                let bcols = back_text.chars().count();
                let brect = cv.draw_pill(
                    left_cursor_col,
                    1,
                    bcols,
                    palette::BTN_CHROME_BG,
                    palette::BG_CHAT_HEADER,
                );
                cv.draw_cells(
                    left_cursor_col,
                    1,
                    &back_text,
                    bcols,
                    palette::BTN_CHROME_FG,
                    palette::BTN_CHROME_BG,
                    true,
                );
                layout.back_btn_rect = Some(brect);
                left_cursor_col += bcols + 2;
            }

            // Right-side header buttons: `[Sync]` and `[Find]` (when width permits).
            if right_cursor_col > left_cursor_col + 20 {
                let sync_lbl = "Sync";
                let scols = sync_lbl.chars().count();
                let scol = right_cursor_col - scols;
                layout.refresh_btn_rect =
                    cv.draw_pill(scol, 1, scols, palette::BTN_CHROME_BG, palette::BG_CHAT_HEADER);
                cv.draw_cells(
                    scol,
                    1,
                    sync_lbl,
                    scols,
                    palette::BTN_CHROME_FG,
                    palette::BTN_CHROME_BG,
                    true,
                );
                right_cursor_col = scol.saturating_sub(1);
            }
            if right_cursor_col > left_cursor_col + 16 {
                let find_lbl = "Find";
                let fcols = find_lbl.chars().count();
                let fcol = right_cursor_col - fcols;
                let fbg = if self.focus == GuiFocus::Search || !self.search_query.is_empty() {
                    palette::ACCENT_PRIMARY
                } else {
                    palette::BTN_CHROME_BG
                };
                layout.search_btn_rect = cv.draw_pill(fcol, 1, fcols, fbg, palette::BG_CHAT_HEADER);
                cv.draw_cells(fcol, 1, find_lbl, fcols, palette::BADGE_UNREAD_FG, fbg, true);
                right_cursor_col = fcol.saturating_sub(1);
            }

            // Semantic E2EE trust badge (`E2EE`, `E2EE verified` + safety number snippet, or `KEY CHANGED!`).
            let (pill_bg, pill_fg) = trust.pill_colors();
            let sn_short = self
                .safety_number
                .as_deref()
                .filter(|s| s.len() >= 11)
                .map(|s| &s[..11]);
            let trust_label = match (trust, sn_short, right_cursor_col.saturating_sub(left_cursor_col) >= 34) {
                (GuiTrustState::KeyChanged, _, _) => String::from("KEY CHANGED!"),
                (GuiTrustState::Verified, Some(sn), true) => format!("E2EE verified {sn}"),
                (GuiTrustState::Verified, _, _) => String::from("E2EE verified"),
                (GuiTrustState::Tofu, Some(sn), true) => format!("E2EE {sn}"),
                (GuiTrustState::Tofu, _, _) => String::from("E2EE"),
            };
            let tcols = trust_label.chars().count();
            if right_cursor_col >= left_cursor_col + tcols + 2 {
                let tcol = right_cursor_col - tcols;
                layout.trust_badge_rect = cv.draw_pill(tcol, 1, tcols, pill_bg, palette::BG_CHAT_HEADER);
                cv.draw_cells(tcol, 1, &trust_label, tcols, pill_fg, pill_bg, true);
                right_cursor_col = tcol.saturating_sub(1);
            }

            // Active peer / room title on the left of the conversation header.
            let peer_title = match self.active_label() {
                Some(lbl) => sanitize_gui_text(lbl),
                None => String::from("(no conversation)"),
            };
            let title_room = right_cursor_col.saturating_sub(left_cursor_col);
            if title_room > 0 {
                cv.draw_cells(
                    left_cursor_col,
                    1,
                    &peer_title,
                    title_room,
                    palette::FG_PRIMARY,
                    palette::BG_CHAT_HEADER,
                    false,
                );
            }

            // Optional sub-header strips starting at `row = 3` (`y = 48`).
            let mut next_content_row = 3usize;

            // 1) `KEY CHANGED!` crimson warning banner (`MC-12.3`).
            if trust == GuiTrustState::KeyChanged && next_content_row + 2 < status_row {
                let by = (next_content_row * 16).saturating_sub(6);
                let brect = PxRect::new(chat_x, by, chat_w, 28);
                cv.fill_rect(brect, palette::TRUST_CHANGED_BG);
                cv.fill_rect(
                    PxRect::new(chat_x, brect.bottom() - 1, chat_w, 1),
                    palette::TRUST_CHANGED_FG,
                );
                let warn_msg = "! KEY CHANGED! X25519 key changed: msg safety (MC-12.3)";
                cv.draw_cells(
                    chat_left_col + 1,
                    next_content_row,
                    warn_msg,
                    chat_cols.saturating_sub(2),
                    palette::TRUST_CHANGED_FG,
                    palette::TRUST_CHANGED_BG,
                    false,
                );
                layout.warning_banner_rect = Some(brect);
                next_content_row += 2;
            } else if self.show_full_safety && next_content_row + 2 < status_row {
                let by = (next_content_row * 16).saturating_sub(6);
                let brect = PxRect::new(chat_x, by, chat_w, 28);
                cv.fill_rect(brect, palette::BG_SUB_BAR);
                cv.fill_rect(PxRect::new(chat_x, brect.bottom() - 1, chat_w, 1), palette::DIVIDER);
                let sn_line = match &self.safety_number {
                    Some(sn) => format!("Safety #: {}", sanitize_gui_text(sn)),
                    None => String::from("Safety #: (verify direct peer with msg safety <peer>)"),
                };
                cv.draw_cells(
                    chat_left_col + 1,
                    next_content_row,
                    &sn_line,
                    chat_cols.saturating_sub(2),
                    palette::TRUST_VERIFIED_FG,
                    palette::BG_SUB_BAR,
                    false,
                );
                layout.safety_banner_rect = Some(brect);
                next_content_row += 2;
            }

            // 2) Open-peer modal bar or Search/filter bar.
            if self.focus == GuiFocus::OpenPeer && next_content_row + 2 < status_row {
                self.render_open_bar(&mut cv, &mut layout, chat_left_col, chat_cols, next_content_row);
                next_content_row += 2;
            } else if (self.focus == GuiFocus::Search || !self.search_query.is_empty())
                && next_content_row + 2 < status_row
            {
                self.render_search_bar(&mut cv, &mut layout, chat_left_col, chat_cols, next_content_row);
                next_content_row += 2;
            }

            // Bottom compose panel (`1` or `2` text rows ending at `status_row - 2`, leaving `status_row - 1` for borders).
            let compose_lines = if self.compose.contains('\n') && status_row >= next_content_row + 7 {
                2usize
            } else {
                1usize
            };
            let compose_first_row = status_row.saturating_sub(compose_lines + 1);
            let compose_panel_top = (compose_first_row * 16).saturating_sub(10);
            let compose_panel_rect = PxRect::new(
                chat_x,
                compose_panel_top,
                chat_w,
                status_top_px.saturating_sub(compose_panel_top),
            );
            cv.fill_rect(compose_panel_rect, palette::BG_COMPOSE_PANEL);
            cv.fill_rect(PxRect::new(chat_x, compose_panel_top, chat_w, 1), palette::DIVIDER);

            let send_cols = 6usize;
            let send_col = (chat_left_col + chat_cols).saturating_sub(send_cols + 1);
            let box_left_col = chat_left_col + 1;
            let box_cols = send_col.saturating_sub(box_left_col + 1).max(4);
            let box_rect = PxRect::new(
                box_left_col * 8 - 4,
                compose_first_row * 16 - 4,
                box_cols * 8 + 8,
                compose_lines * 16 + 8,
            );
            let box_border = if self.focus == GuiFocus::Compose {
                palette::ACCENT_PRIMARY
            } else {
                palette::DIVIDER
            };
            cv.draw_rounded_card(box_rect, palette::BG_INPUT_BOX, box_border, palette::BG_COMPOSE_PANEL);
            layout.compose_box_rect = box_rect;

            let can_send = !self.compose.trim().is_empty() && self.active_target().is_some();
            let send_bg = if can_send {
                palette::BTN_SEND_BG
            } else {
                palette::BTN_SEND_DISABLED_BG
            };
            let send_row = compose_first_row + compose_lines - 1;
            let send_rect = PxRect::new(send_col * 8 - 3, send_row * 16 - 4, send_cols * 8 + 6, 24);
            cv.draw_rounded_card(send_rect, send_bg, send_bg, palette::BG_COMPOSE_PANEL);
            cv.draw_cells(
                send_col,
                send_row,
                " Send ",
                send_cols,
                palette::BTN_SEND_FG,
                send_bg,
                true,
            );
            layout.send_btn_rect = send_rect;

            // Compose text or placeholder.
            if self.compose.is_empty() && self.focus != GuiFocus::Compose {
                let placeholder = match self.active_label() {
                    Some(t) => format!("Message {} (/send <path> attaches)…", sanitize_gui_text(t)),
                    None => String::from("Open or select a chat to message…"),
                };
                cv.draw_cells(
                    box_left_col,
                    compose_first_row,
                    &placeholder,
                    box_cols,
                    palette::FG_MUTED,
                    palette::BG_INPUT_BOX,
                    true,
                );
            } else {
                let clean_comp = sanitize_gui_text(&self.compose);
                let mut disp = clean_comp;
                if self.focus == GuiFocus::Compose {
                    disp.push('_');
                }
                if compose_lines == 1 {
                    let flat = disp.replace('\n', "\\n");
                    let char_cnt = flat.chars().count();
                    let tail: String = flat
                        .chars()
                        .skip(char_cnt.saturating_sub(box_cols))
                        .collect();
                    cv.draw_cells(
                        box_left_col,
                        compose_first_row,
                        &tail,
                        box_cols,
                        palette::FG_PRIMARY,
                        palette::BG_INPUT_BOX,
                        true,
                    );
                } else {
                    let mut wrapped = Vec::new();
                    for p in disp.split('\n') {
                        for w in wrap_words(p, box_cols) {
                            wrapped.push(w);
                        }
                    }
                    let start = wrapped.len().saturating_sub(compose_lines);
                    for r in 0..compose_lines {
                        let line_str = wrapped.get(start + r).map(String::as_str).unwrap_or("");
                        cv.draw_cells(
                            box_left_col,
                            compose_first_row + r,
                            line_str,
                            box_cols,
                            palette::FG_PRIMARY,
                            palette::BG_INPUT_BOX,
                            true,
                        );
                    }
                }
            }

            // Scrollable message bubbles viewport (`next_content_row .. compose_first_row - 1`).
            let msg_end_row = compose_first_row.saturating_sub(1);
            let msg_top_px = (next_content_row * 16).saturating_sub(6);
            layout.messages_rect = PxRect::new(
                chat_x,
                msg_top_px,
                chat_w,
                compose_panel_top.saturating_sub(msg_top_px),
            );

            if msg_end_row > next_content_row {
                let viewport_rows = msg_end_row - next_content_row;
                self.viewport_rows = viewport_rows;
                self.render_bubbles(
                    &mut cv,
                    &mut layout,
                    chat_left_col,
                    chat_cols,
                    next_content_row,
                    msg_end_row,
                );
            }
        }

        // Bottom status strip (`status_row`).
        cv.fill_rect(status_rect, palette::BG_STATUS_BAR);
        cv.fill_rect(PxRect::new(0, status_rect.y, width, 1), palette::DIVIDER);
        let scroll_tag = if self.scroll_from_bottom > 0 {
            format!(" [+{} rows]", self.scroll_from_bottom)
        } else {
            String::new()
        };
        let status_clean = format!("{}{}", sanitize_gui_text(&self.status), scroll_tag);
        cv.draw_cells(
            1,
            status_row,
            &status_clean,
            total_cols.saturating_sub(2),
            palette::FG_MUTED,
            palette::BG_STATUS_BAR,
            false,
        );

        self.last_layout = layout;
    }

    fn render_search_bar(
        &self,
        cv: &mut FrameCanvas<'_>,
        layout: &mut GuiLayout,
        left_col: usize,
        cols: usize,
        row: usize,
    ) {
        let bx = left_col * 8;
        let bw = cols * 8;
        let by = (row * 16).saturating_sub(6);
        let bar_rect = PxRect::new(bx, by, bw, 28);
        cv.fill_rect(bar_rect, palette::BG_SUB_BAR);
        cv.fill_rect(PxRect::new(bx, bar_rect.bottom() - 1, bw, 1), palette::DIVIDER);
        layout.search_bar_rect = Some(bar_rect);

        let mut right = left_col + cols.saturating_sub(1);
        if cols >= 20 {
            let x_col = right - 3;
            layout.search_clear_rect = Some(cv.draw_pill(x_col, row, 3, palette::BTN_CHROME_BG, palette::BG_SUB_BAR));
            cv.draw_cells(x_col, row, " x ", 3, palette::BTN_CHROME_FG, palette::BTN_CHROME_BG, true);
            right = x_col.saturating_sub(1);

            let n_col = right - 3;
            layout.search_next_rect = Some(cv.draw_pill(n_col, row, 3, palette::BTN_CHROME_BG, palette::BG_SUB_BAR));
            cv.draw_cells(n_col, row, " > ", 3, palette::BTN_CHROME_FG, palette::BTN_CHROME_BG, true);
            right = n_col.saturating_sub(1);

            let p_col = right - 3;
            layout.search_prev_rect = Some(cv.draw_pill(p_col, row, 3, palette::BTN_CHROME_BG, palette::BG_SUB_BAR));
            cv.draw_cells(p_col, row, " < ", 3, palette::BTN_CHROME_FG, palette::BTN_CHROME_BG, true);
            right = p_col.saturating_sub(1);
        }

        let caret = if self.focus == GuiFocus::Search { "_" } else { "" };
        let count_note = if self.search_query.trim().is_empty() {
            String::new()
        } else if self.search_hits.is_empty() {
            String::from(" (0)")
        } else {
            format!(" ({}/{})", self.search_cursor + 1, self.search_hits.len())
        };
        let line = format!(
            "Find: {}{caret}{count_note}",
            sanitize_gui_text(&self.search_query)
        );
        let box_cols = right.saturating_sub(left_col + 1);
        if box_cols > 0 {
            cv.draw_cells(
                left_col + 1,
                row,
                &line,
                box_cols,
                palette::FG_PRIMARY,
                palette::BG_SUB_BAR,
                true,
            );
        }
    }

    fn render_open_bar(
        &self,
        cv: &mut FrameCanvas<'_>,
        layout: &mut GuiLayout,
        left_col: usize,
        cols: usize,
        row: usize,
    ) {
        let bx = left_col * 8;
        let bw = cols * 8;
        let by = (row * 16).saturating_sub(6);
        let bar_rect = PxRect::new(bx, by, bw, 28);
        cv.fill_rect(bar_rect, palette::BG_SUB_BAR);
        cv.fill_rect(PxRect::new(bx, bar_rect.bottom() - 1, bw, 1), palette::DIVIDER);
        layout.open_bar_rect = Some(bar_rect);

        let mut right = left_col + cols.saturating_sub(1);
        if cols >= 18 {
            let c_col = right - 3;
            layout.open_cancel_rect = Some(cv.draw_pill(c_col, row, 3, palette::BTN_CHROME_BG, palette::BG_SUB_BAR));
            cv.draw_cells(c_col, row, " x ", 3, palette::BTN_CHROME_FG, palette::BTN_CHROME_BG, true);
            right = c_col.saturating_sub(1);

            let o_col = right - 4;
            layout.open_confirm_rect = Some(cv.draw_pill(o_col, row, 4, palette::BTN_SEND_BG, palette::BG_SUB_BAR));
            cv.draw_cells(o_col, row, "Open", 4, palette::BTN_SEND_FG, palette::BTN_SEND_BG, true);
            right = o_col.saturating_sub(1);
        }
        let line = format!("Open chat: {}_", sanitize_gui_text(&self.open_peer_input));
        let room = right.saturating_sub(left_col + 1);
        if room > 0 {
            cv.draw_cells(
                left_col + 1,
                row,
                &line,
                room,
                palette::FG_PRIMARY,
                palette::BG_SUB_BAR,
                true,
            );
        }
    }

    fn render_bubbles(
        &mut self,
        cv: &mut FrameCanvas<'_>,
        layout: &mut GuiLayout,
        left_col: usize,
        cols: usize,
        first_row: usize,
        end_row: usize,
    ) {
        let viewport_rows = end_row - first_row;
        let bubbles = self.prepare_bubbles(cols);
        if bubbles.is_empty() {
            let empty_msg = if self.active_target().is_some() {
                "(no messages yet — click below or press Enter to compose)"
            } else {
                "(no active chat — click + or press 'o' to open peer/#room)"
            };
            cv.draw_cells(
                left_col + 2,
                first_row,
                empty_msg,
                cols.saturating_sub(4),
                palette::FG_MUTED,
                palette::BG_APP,
                false,
            );
            return;
        }

        // Virtual row coordinates: each bubble spans `b.total_rows` rows followed by 1 blank gap row.
        let mut total_virtual_rows = 0usize;
        let mut starts = Vec::with_capacity(bubbles.len());
        for b in &bubbles {
            starts.push(total_virtual_rows);
            total_virtual_rows += b.total_rows + 1;
        }
        let total_virtual_rows = total_virtual_rows.saturating_sub(1);
        let max_scroll = total_virtual_rows.saturating_sub(viewport_rows);
        if self.scroll_from_bottom > max_scroll {
            self.scroll_from_bottom = max_scroll;
        }
        let view_top = max_scroll - self.scroll_from_bottom;
        let view_bottom = view_top + viewport_rows;

        for (b, &v_start) in bubbles.iter().zip(starts.iter()) {
            let v_end = v_start + b.total_rows;
            if v_end <= view_top || v_start >= view_bottom {
                continue;
            }
            let vis_v0 = v_start.max(view_top);
            let vis_v1 = v_end.min(view_bottom);
            let screen_r0 = first_row + (vis_v0 - view_top);
            let screen_r1 = first_row + (vis_v1 - view_top);

            let c_start = if b.outgoing {
                (left_col + cols).saturating_sub(b.bubble_cols + 2)
            } else {
                left_col + 2
            };
            let inner_col = c_start + 1;
            let inner_cols = b.bubble_cols.saturating_sub(2);

            let (fill_bg, border_col) = if b.search_hit {
                (palette::BUBBLE_SEARCH_BG, palette::BUBBLE_SEARCH_BORDER)
            } else if b.outgoing {
                (palette::BUBBLE_OUT_BG, palette::BUBBLE_OUT_BORDER)
            } else {
                (palette::BUBBLE_IN_BG, palette::BUBBLE_IN_BORDER)
            };

            let card_rect = PxRect::new(
                c_start * 8 - 5,
                screen_r0 * 16 - 4,
                b.bubble_cols * 8 + 10,
                (screen_r1 - screen_r0) * 16 + 8,
            );
            cv.draw_rounded_card(card_rect, fill_bg, border_col, palette::BG_APP);
            if !b.outgoing && card_rect.h >= 8 {
                cv.fill_rect(
                    PxRect::new(card_rect.x + 1, card_rect.y + 3, 3, card_rect.h - 6),
                    palette::ACCENT_INCOMING,
                );
            }

            let mut att_hits = Vec::new();
            for local_r in (vis_v0 - v_start)..(vis_v1 - v_start) {
                let s_row = first_row + (v_start + local_r - view_top);
                // Fill entire bubble row interior first so glyph cells never see card border colours.
                cv.draw_cells(c_start, s_row, "", b.bubble_cols, palette::FG_PRIMARY, fill_bg, true);

                if local_r == 0 {
                    // Header row: `#seq sender HH:MM` + optional `[delivered]` / `[read]` mark.
                    let mark_str = b.mark.suffix();
                    let mark_cols = mark_str.chars().count();
                    let head_room = inner_cols.saturating_sub(mark_cols);
                    let sender_fg = if b.outgoing {
                        palette::FG_SENDER_OUT
                    } else {
                        palette::FG_SENDER_IN
                    };
                    let head_text = format!("#{} {} {}", b.seq, b.sender_clean, b.time_clean);
                    cv.draw_cells(inner_col, s_row, &head_text, head_room, sender_fg, fill_bg, true);
                    if mark_cols > 0 && inner_cols >= mark_cols {
                        let mark_fg = match b.mark {
                            DeliveryMark::Read => palette::FG_MARK_READ,
                            DeliveryMark::Delivered => palette::FG_MARK_DELIVERED,
                            DeliveryMark::None => palette::FG_MUTED,
                        };
                        cv.draw_cells(
                            inner_col + inner_cols - mark_cols,
                            s_row,
                            mark_str,
                            mark_cols,
                            mark_fg,
                            fill_bg,
                            true,
                        );
                    }
                } else if local_r <= b.body_lines.len() {
                    let line = &b.body_lines[local_r - 1];
                    cv.draw_cells(inner_col, s_row, line, inner_cols, palette::FG_PRIMARY, fill_bg, true);
                } else {
                    let att_idx = local_r - 1 - b.body_lines.len();
                    if let Some(att) = b.attachments.get(att_idx) {
                        let save_lbl = " Save ";
                        let save_cols = save_lbl.chars().count();
                        let tag_cols = inner_cols.saturating_sub(save_cols + 1);
                        // Attachment card strip + left accent bar outside glyph cell.
                        cv.fill_rect(
                            PxRect::new(inner_col * 8 - 3, s_row * 16 + 1, 2, 14),
                            palette::FILE_CARD_BORDER,
                        );
                        cv.draw_cells(
                            inner_col,
                            s_row,
                            &att.card_tag,
                            tag_cols,
                            palette::FG_PRIMARY,
                            palette::FILE_CARD_BG,
                            true,
                        );
                        let save_col = inner_col + inner_cols.saturating_sub(save_cols);
                        cv.draw_cells(
                            save_col,
                            s_row,
                            save_lbl,
                            save_cols,
                            palette::BTN_SAVE_FG,
                            palette::BTN_SAVE_BG,
                            true,
                        );
                        let card_r = PxRect::new(inner_col * 8 - 3, s_row * 16, inner_cols * 8 + 3, 16);
                        let save_r = PxRect::new(save_col * 8, s_row * 16, save_cols * 8, 16);
                        att_hits.push(AttachmentHit {
                            msg_seq: b.seq,
                            file_id: att.file_id.clone(),
                            dest_path: att.dest_path.clone(),
                            label: att.card_tag.clone(),
                            card_rect: card_r,
                            save_btn_rect: save_r,
                        });
                    }
                }
            }

            layout.bubble_rects.push(BubbleHit {
                msg_seq: b.seq,
                outgoing: b.outgoing,
                search_hit: b.search_hit,
                rect: card_rect,
                attachments: att_hits,
            });
        }
    }
}

fn wrap_words(line: &str, width: usize) -> Vec<String> {
    let w_lim = width.max(1);
    if line.chars().count() <= w_lim {
        return alloc::vec![String::from(line)];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    let mut col = 0usize;
    for word in line.split(' ') {
        let wlen = word.chars().count();
        if col == 0 {
            if wlen <= w_lim {
                current.push_str(word);
                col = wlen;
            } else {
                for ch in word.chars() {
                    current.push(ch);
                    col += 1;
                    if col >= w_lim {
                        out.push(core::mem::take(&mut current));
                        col = 0;
                    }
                }
            }
        } else if col + 1 + wlen <= w_lim {
            current.push(' ');
            current.push_str(word);
            col += 1 + wlen;
        } else {
            out.push(core::mem::take(&mut current));
            col = 0;
            if wlen <= w_lim {
                current.push_str(word);
                col = wlen;
            } else {
                for ch in word.chars() {
                    current.push(ch);
                    col += 1;
                    if col >= w_lim {
                        out.push(core::mem::take(&mut current));
                        col = 0;
                    }
                }
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
