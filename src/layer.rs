#![forbid(unsafe_code)]

use satuk::config::Edge;

pub const BAR_THICKNESS: u32 = 32;
pub const ANCHOR_TOP: u32 = 1;
pub const ANCHOR_BOTTOM: u32 = 2;
pub const ANCHOR_LEFT: u32 = 4;
pub const ANCHOR_RIGHT: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerPlan {
    pub anchor_bits: u32,
    pub exclusive_zone: i32,
    pub width: u32,
    pub height: u32,
}

pub fn plan(edge: Edge, length: u32) -> LayerPlan {
    match edge {
        Edge::Top => LayerPlan {
            anchor_bits: ANCHOR_TOP | ANCHOR_LEFT | ANCHOR_RIGHT,
            exclusive_zone: BAR_THICKNESS as i32,
            width: length,
            height: BAR_THICKNESS,
        },
        Edge::Bottom => LayerPlan {
            anchor_bits: ANCHOR_BOTTOM | ANCHOR_LEFT | ANCHOR_RIGHT,
            exclusive_zone: BAR_THICKNESS as i32,
            width: length,
            height: BAR_THICKNESS,
        },
        Edge::Left => LayerPlan {
            anchor_bits: ANCHOR_LEFT | ANCHOR_TOP | ANCHOR_BOTTOM,
            exclusive_zone: BAR_THICKNESS as i32,
            width: BAR_THICKNESS,
            height: length,
        },
        Edge::Right => LayerPlan {
            anchor_bits: ANCHOR_RIGHT | ANCHOR_TOP | ANCHOR_BOTTOM,
            exclusive_zone: BAR_THICKNESS as i32,
            width: BAR_THICKNESS,
            height: length,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn top_bar_anchors_fill_width_and_reserve_height() {
        let plan = plan(Edge::Top, 1024);
        assert_eq!(plan.anchor_bits, ANCHOR_TOP | ANCHOR_LEFT | ANCHOR_RIGHT);
        assert_eq!(plan.exclusive_zone, 32);
        assert_eq!((plan.width, plan.height), (1024, 32));
    }

    #[test]
    fn bottom_bar_anchors_the_bottom_edge() {
        let plan = plan(Edge::Bottom, 800);
        assert_eq!(plan.anchor_bits, ANCHOR_BOTTOM | ANCHOR_LEFT | ANCHOR_RIGHT);
        assert_eq!(plan.exclusive_zone, 32);
        assert_eq!((plan.width, plan.height), (800, 32));
    }

    #[test]
    fn side_bars_anchor_top_bottom_and_reserve_width() {
        let left = plan(Edge::Left, 768);
        assert_eq!(left.anchor_bits, ANCHOR_LEFT | ANCHOR_TOP | ANCHOR_BOTTOM);
        assert_eq!(left.exclusive_zone, 32);
        assert_eq!((left.width, left.height), (32, 768));
        let right = plan(Edge::Right, 768);
        assert_eq!(right.anchor_bits, ANCHOR_RIGHT | ANCHOR_TOP | ANCHOR_BOTTOM);
        assert_eq!((right.width, right.height), (32, 768));
    }
}
