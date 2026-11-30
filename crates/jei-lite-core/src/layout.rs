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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemGridOverlayLayout {
    pub bounds: Rect,
    pub slot_size: i32,
    pub columns: usize,
    pub rows: usize,
}

impl ItemGridOverlayLayout {
    #[must_use]
    pub fn compute(bounds: Rect, slot_size: i32, exclusions: &GuiExclusionArea) -> Self {
        let slot_size = slot_size.max(1);
        let columns = (bounds.width / slot_size).max(0) as usize;
        let rows = (bounds.height / slot_size).max(0) as usize;
        let visible_slots = Self::count_visible(bounds, slot_size, columns, rows, exclusions);
        let _ = visible_slots;
        Self {
            bounds,
            slot_size,
            columns,
            rows,
        }
    }

    fn count_visible(
        bounds: Rect,
        slot_size: i32,
        columns: usize,
        rows: usize,
        exclusions: &GuiExclusionArea,
    ) -> usize {
        let mut count = 0;
        for row in 0..rows {
            for col in 0..columns {
                let slot_rect = Rect::new(
                    bounds.x + (col as i32) * slot_size,
                    bounds.y + (row as i32) * slot_size,
                    slot_size,
                    slot_size,
                );
                if !exclusions.zones.iter().any(|z| z.intersects(&slot_rect)) {
                    count += 1;
                }
            }
        }
        count
    }

    #[must_use]
    pub fn page_capacity(&self, exclusions: &GuiExclusionArea) -> usize {
        Self::count_visible(
            self.bounds,
            self.slot_size,
            self.columns,
            self.rows,
            exclusions,
        )
    }
}
