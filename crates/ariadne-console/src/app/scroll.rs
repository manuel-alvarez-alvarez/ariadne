//! Where the transcript view is (sessions-terminals-and-logs, "Following
//! view"). The view follows the end of the transcript, or it holds the blocks
//! that it showed. A held view keeps each block on the screen with the line it
//! starts at, counted from the top line of the view, and its length. Lines that
//! come or go above it do not move it, and a resize keeps its top block at the
//! top.

use std::collections::HashMap;

use super::{App, Item};

/// What a line of the transcript belongs to: an item, the divider and the
/// prompt of a turn, a whole message or question step, or the login view.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Block {
    Item(Item),
    Turn(String),
    Step(String),
    /// The login view.
    Login,
}

/// The blocks a held view showed at a width, each with the line it starts
/// at, counted from the top line of the view, and its length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Anchor {
    width: u16,
    blocks: Vec<(Block, isize, usize)>,
}

/// The last block of a transcript and its length, so that lines that come
/// at the end are seen.
pub(super) type Tail = Option<(Block, usize)>;

/// The blocks of the whole transcript, in screen order, each with its first
/// line.
#[derive(Debug, Default)]
pub(super) struct Blocks {
    starts: Vec<(Block, usize)>,
    index: HashMap<Block, usize>,
    total: usize,
}

impl Blocks {
    /// The blocks of a transcript of `total` lines. A block that shows twice
    /// starts at its first line.
    pub(super) fn new(blocks: impl IntoIterator<Item = (Block, usize)>, total: usize) -> Self {
        let mut held = Self {
            total,
            ..Self::default()
        };
        for (block, start) in blocks {
            if !held.index.contains_key(&block) {
                held.index.insert(block.clone(), held.starts.len());
                held.starts.push((block, start));
            }
        }
        held
    }

    /// The first line of `block`, where it is drawn.
    pub(super) fn start(&self, block: &Block) -> Option<usize> {
        self.index.get(block).map(|at| self.starts[*at].1)
    }

    /// The length of the block at `index` of the starts.
    fn length(&self, index: usize) -> usize {
        let end = self
            .starts
            .get(index + 1)
            .map_or(self.total, |(_, next)| *next);
        end - self.starts[index].1
    }

    /// The last block and its length.
    pub(super) fn tail(&self) -> Tail {
        let last = self.starts.len().checked_sub(1)?;
        Some((self.starts[last].0.clone(), self.length(last)))
    }

    /// What a view at `width` holds when its top line is `top` and it shows
    /// `height` lines: the block that holds the top line, and each block
    /// that starts on the screen.
    pub(super) fn anchor(&self, top: usize, height: usize, width: u16) -> Anchor {
        let first = self
            .starts
            .partition_point(|(_, start)| *start <= top)
            .saturating_sub(1);
        let end = top + height.max(1);
        let blocks = (first..self.starts.len())
            .take_while(|index| self.starts[*index].1 < end)
            .map(|index| {
                let (block, start) = &self.starts[index];
                (
                    block.clone(),
                    *start as isize - top as isize,
                    self.length(index),
                )
            })
            .collect();
        Anchor { width, blocks }
    }

    /// The top line of a view at `width` that held `anchor`. At the same
    /// width, the first block still drawn at its length holds the view, so a
    /// block that changed does not move the blocks under it. At a new width,
    /// or where every block changed, the first block still drawn holds it.
    /// A top line inside a block stays inside it.
    pub(super) fn top(&self, anchor: &Anchor, width: u16) -> Option<usize> {
        let drawn = |(block, at, length): &(Block, isize, usize)| {
            let index = *self.index.get(block)?;
            Some((index, *at, *length))
        };
        let same = |(index, _, length): &(usize, isize, usize)| self.length(*index) == *length;
        let held = match anchor.width == width {
            true => anchor
                .blocks
                .iter()
                .filter_map(drawn)
                .find(same)
                .or_else(|| anchor.blocks.iter().find_map(drawn)),
            false => anchor.blocks.iter().find_map(drawn),
        };
        let (index, at, _) = held?;
        let start = self.starts[index].1;
        Some(match usize::try_from(at) {
            Ok(below) => start.saturating_sub(below),
            Err(_) => start + at.unsigned_abs().min(self.length(index).saturating_sub(1)),
        })
    }
}

impl App {
    /// Whether the view follows the end of the transcript.
    pub(super) fn follows(&self) -> bool {
        self.scroll.borrow().is_none()
    }

    /// Follow the end of the transcript again.
    pub(super) fn follow(&self) {
        self.scroll.replace(None);
        self.left_at.replace(None);
    }

    /// Hold the view on `anchor`. A view that followed notes the end of the
    /// transcript it left, so that later lines there show the sign.
    pub(super) fn hold(&self, anchor: Anchor, blocks: &Blocks) {
        if self.follows() {
            self.left_at.replace(Some(blocks.tail()));
        }
        self.scroll.replace(Some(anchor));
    }

    /// Keep the head row of `item` on its screen row at the next draw.
    pub(super) fn pin(&self, item: &Item) {
        let layout = self.layout.borrow();
        let row = layout
            .blocks
            .start(&Block::Item(item.clone()))
            .and_then(|head| head.checked_sub(layout.top))
            .filter(|row| *row < usize::from(layout.area.height));
        if let Some(row) = row {
            self.pin.replace(Some((item.clone(), row)));
        }
    }

    /// Keep the head row of `item` on its screen row, as `pin` does, and
    /// show the body of the block at the draws that follow, until it shows
    /// or the reader moves the view.
    pub(super) fn unfold(&self, item: &Item) {
        self.pin(item);
        self.unfold.replace(self.pin.borrow().clone());
    }

    /// Scroll a screen up or down.
    pub(super) fn page(&mut self, down: bool) {
        let page = usize::from(self.layout.borrow().area.height.saturating_sub(1)).max(1);
        self.scroll_by(page, down);
    }

    /// Scroll `lines` up or down from the screen the reader sees. A view
    /// that reaches the end follows what comes.
    pub(super) fn scroll_by(&mut self, lines: usize, down: bool) {
        self.unfold.replace(None);
        let layout = self.layout.borrow();
        let bottom = layout.bottom();
        // The view as the next draw shows it: a scroll since the last draw
        // counts.
        let width = layout.area.width;
        let from = match &*self.scroll.borrow() {
            None => bottom,
            Some(anchor) => layout.blocks.top(anchor, width).unwrap_or(layout.top),
        };
        let top = match down {
            true => from + lines,
            false => from.saturating_sub(lines),
        };
        if top >= bottom && (down || self.follows()) {
            drop(layout);
            self.follow();
            return;
        }
        let top = top.min(layout.total.saturating_sub(1));
        let anchor = layout
            .blocks
            .anchor(top, usize::from(layout.area.height), width);
        self.hold(anchor, &layout.blocks);
    }

    /// Whether the sign of new lines below the view shows: the view holds,
    /// lines are below it, and the end of the transcript is not the end the
    /// view left.
    pub(super) fn new_lines_below(&self, blocks: &Blocks, top: usize, height: usize) -> bool {
        let Some(left) = &*self.left_at.borrow() else {
            return false;
        };
        let tail = blocks.tail();
        let grew = match (left, &tail) {
            (Some((block, length)), Some((now, now_length))) => block != now || now_length > length,
            (None, now) => now.is_some(),
            (Some(_), None) => false,
        };
        grew && top + height < blocks.total
    }
}
