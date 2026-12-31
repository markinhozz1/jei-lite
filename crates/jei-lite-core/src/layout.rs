//! Cálculo de grade paginada e áreas de exclusão da barra lateral do JEI.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub const fn intersects(&self, other: &Self) -> bool {
        self.x < other.x + other.width
            && self.x + self.width > other.x
            && self.y < other.y + other.height
            && self.y + self.height > other.y
    }
}

#[derive(Clone, Debug, Default)]
pub struct GuiExclusionArea {
    pub zones: Vec<Rect>,
}

impl GuiExclusionArea {
    pub fn push(&mut self, rect: Rect) {
        if rect.width > 0 && rect.height > 0 {
            self.zones.push(rect);
        }
    }

    #[must_use]
    pub fn blocks(&self, rect: &Rect) -> bool {
        self.zones.iter().any(|z| z.intersects(rect))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemGridOverlayLayout {
    pub bounds: Rect,
    pub slot_size: i32,
    pub columns: usize,
    pub rows: usize,
}

impl ItemGridOverlayLayout {
    #[must_use]
    pub fn compute(bounds: Rect, slot_size: i32, _exclusions: &GuiExclusionArea) -> Self {
        let slot_size = slot_size.max(1);
        let columns = (bounds.width / slot_size).max(0) as usize;
        let rows = (bounds.height / slot_size).max(0) as usize;
        Self {
            bounds,
            slot_size,
            columns,
            rows,
        }
    }

    /// Retorna todas as posições `(col, row, rect)` livres de áreas de exclusão.
    #[must_use]
    pub fn visible_slots(&self, exclusions: &GuiExclusionArea) -> Vec<(usize, usize, Rect)> {
        let mut out = Vec::with_capacity(self.columns.saturating_mul(self.rows));
        for row in 0..self.rows {
            for col in 0..self.columns {
                let slot_rect = Rect::new(
                    self.bounds.x + (col as i32) * self.slot_size,
                    self.bounds.y + (row as i32) * self.slot_size,
                    self.slot_size,
                    self.slot_size,
                );
                if !exclusions.blocks(&slot_rect) {
                    out.push((col, row, slot_rect));
                }
            }
        }
        out
    }

    #[must_use]
    pub fn page_capacity(&self, exclusions: &GuiExclusionArea) -> usize {
        self.visible_slots(exclusions).len()
    }
}
