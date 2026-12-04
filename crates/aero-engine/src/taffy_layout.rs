//! `taffy 0.16` Flexbox & CSS Grid layout adapter for Aero's `LayoutBox` tree.

use taffy::prelude::*;

use crate::css::Value;
use crate::layout::{Dimensions, LayoutBox};
use crate::style::{Position, StyledNode};

fn kw(style: Option<&StyledNode>, prop: &str) -> Option<String> {
    style.and_then(|s| match s.value(prop) {
        Some(Value::Keyword(k)) => Some(k.to_ascii_lowercase()),
        _ => None,
    })
}

fn px_or_pct(style: Option<&StyledNode>, prop: &str) -> Dimension {
    match style.and_then(|s| s.value(prop)) {
        Some(Value::Length(n, crate::css::Unit::Percent)) => Dimension::percent(*n / 100.0),
        Some(v) => {
            let px = v.to_px();
            if px > 0.0 {
                Dimension::length(px)
            } else {
                Dimension::auto()
            }
        }
        None => Dimension::auto(),
    }
}

fn flex_dir(style: Option<&StyledNode>) -> FlexDirection {
    match kw(style, "flex-direction").as_deref() {
        Some("row-reverse") => FlexDirection::RowReverse,
        Some("column") => FlexDirection::Column,
        Some("column-reverse") => FlexDirection::ColumnReverse,
        _ => FlexDirection::Row,
    }
}

fn flex_wrap_val(style: Option<&StyledNode>) -> FlexWrap {
    match kw(style, "flex-wrap").as_deref() {
        Some("wrap") => FlexWrap::Wrap,
        Some("wrap-reverse") => FlexWrap::WrapReverse,
        _ => FlexWrap::NoWrap,
    }
}

fn justify_val(style: Option<&StyledNode>) -> JustifyContent {
    match kw(style, "justify-content").as_deref() {
        Some("flex-start") | Some("start") => JustifyContent::FLEX_START,
        Some("flex-end") | Some("end") => JustifyContent::FLEX_END,
        Some("center") => JustifyContent::CENTER,
        Some("space-between") => JustifyContent::SPACE_BETWEEN,
        Some("space-around") => JustifyContent::SPACE_AROUND,
        Some("space-evenly") => JustifyContent::SPACE_EVENLY,
        _ => JustifyContent::NORMAL,
    }
}

fn align_items_val(style: Option<&StyledNode>) -> AlignItems {
    match kw(style, "align-items").as_deref() {
        Some("flex-start") | Some("start") => AlignItems::FLEX_START,
        Some("flex-end") | Some("end") => AlignItems::FLEX_END,
        Some("center") => AlignItems::CENTER,
        Some("baseline") => AlignItems::BASELINE,
        Some("stretch") => AlignItems::STRETCH,
        _ => AlignItems::STRETCH,
    }
}

fn align_self_val(style: Option<&StyledNode>) -> Option<AlignSelf> {
    match kw(style, "align-self").as_deref() {
        Some("flex-start") | Some("start") => Some(AlignSelf::FLEX_START),
        Some("flex-end") | Some("end") => Some(AlignSelf::FLEX_END),
        Some("center") => Some(AlignSelf::CENTER),
        Some("baseline") => Some(AlignSelf::BASELINE),
        Some("stretch") => Some(AlignSelf::STRETCH),
        _ => None,
    }
}

fn align_content_val(style: Option<&StyledNode>) -> AlignContent {
    match kw(style, "align-content").as_deref() {
        Some("flex-start") | Some("start") => AlignContent::FLEX_START,
        Some("flex-end") | Some("end") => AlignContent::FLEX_END,
        Some("center") => AlignContent::CENTER,
        Some("space-between") => AlignContent::SPACE_BETWEEN,
        Some("space-around") => AlignContent::SPACE_AROUND,
        Some("space-evenly") => AlignContent::SPACE_EVENLY,
        Some("stretch") => AlignContent::STRETCH,
        _ => AlignContent::NORMAL,
    }
}

fn parse_grid_tracks_taffy(spec: &str) -> Vec<GridTemplateComponent<String>> {
    let mut tracks: Vec<GridTemplateComponent<String>> = Vec::new();
    // Expand simple `repeat(N, track)` patterns before tokenizing
    let mut expanded = String::new();
    let mut rest = spec.trim();
    while let Some(pos) = rest.find("repeat(") {
        expanded.push_str(&rest[..pos]);
        let after = &rest[pos + 7..];
        if let Some(end) = after.find(')') {
            if let Some((cnt_s, pat)) = after[..end].split_once(',') {
                if let Ok(cnt) = cnt_s.trim().parse::<usize>() {
                    for _ in 0..cnt.min(64) {
                        expanded.push(' ');
                        expanded.push_str(pat.trim());
                    }
                }
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    expanded.push_str(rest);

    for tok in expanded.split_whitespace() {
        if let Some(n_str) = tok.strip_suffix("fr") {
            if let Ok(v) = n_str.parse::<f32>() {
                let t: GridTemplateComponent<String> = fr(v);
                tracks.push(t);
                continue;
            }
        }
        if let Some(px_str) = tok.strip_suffix("px") {
            if let Ok(v) = px_str.parse::<f32>() {
                let t: GridTemplateComponent<String> = length(v);
                tracks.push(t);
                continue;
            }
        }
        if let Some(pct_str) = tok.strip_suffix('%') {
            if let Ok(v) = pct_str.parse::<f32>() {
                let t: GridTemplateComponent<String> = percent(v / 100.0);
                tracks.push(t);
                continue;
            }
        }
        if tok == "auto" {
            let t: GridTemplateComponent<String> = auto();
            tracks.push(t);
        }
    }
    if tracks.is_empty() {
        let t: GridTemplateComponent<String> = fr(1.0);
        tracks.push(t);
    }
    tracks
}

pub fn layout_container_with_taffy(
    container: &mut LayoutBox,
    containing_block: Dimensions,
    viewport: (f32, f32),
    is_grid: bool,
) {
    container.calculate_block_width_with_viewport(containing_block, viewport);
    container.calculate_block_position(containing_block);

    let style_node = container.get_styled_node();
    let container_w = container.dimensions.content.width.max(0.0);
    let container_h_opt = style_node
        .and_then(|s| s.value("height"))
        .map(|v| {
            v.to_px_with_context(
                16.0,
                viewport.0,
                viewport.1,
                containing_block.content.height,
            )
        })
        .filter(|&h| h > 0.0);

    let col_gap = style_node
        .and_then(|s| s.value("column-gap").or_else(|| s.value("gap")))
        .map(|v| v.to_px())
        .unwrap_or(0.0);
    let row_gap = style_node
        .and_then(|s| s.value("row-gap").or_else(|| s.value("gap")))
        .map(|v| v.to_px())
        .unwrap_or(0.0);

    let mut tree: TaffyTree<()> = TaffyTree::new();
    let mut child_nodes: Vec<(usize, NodeId)> = Vec::new();

    for idx in 0..container.children.len() {
        let pos = container.children[idx]
            .get_styled_node()
            .map(|s| s.position())
            .unwrap_or(Position::Static);
        if matches!(pos, Position::Fixed) {
            container.children[idx].layout_with_viewport(container.dimensions, viewport);
            continue;
        }
        container.children[idx].layout_with_viewport(container.dimensions, viewport);
        let child_dim = container.children[idx].dimensions;
        let bb = child_dim.border_box();
        let cs = container.children[idx].get_styled_node();

        let grow = cs
            .and_then(|s| s.value("flex-grow"))
            .map(|v| v.to_px())
            .unwrap_or(0.0);
        let shrink = cs
            .and_then(|s| s.value("flex-shrink"))
            .map(|v| v.to_px())
            .unwrap_or(1.0);

        let is_col = matches!(
            flex_dir(style_node),
            FlexDirection::Column | FlexDirection::ColumnReverse
        );
        let stretch_cross = matches!(align_items_val(style_node), AlignItems::STRETCH);
        let w_dim = match cs.and_then(|s| s.value("width")) {
            Some(_) => px_or_pct(cs, "width"),
            None if grow > 0.0 || is_grid || (is_col && stretch_cross) => Dimension::auto(),
            None => Dimension::length(bb.width.max(0.0)),
        };
        let h_dim = match cs.and_then(|s| s.value("height")) {
            Some(_) => px_or_pct(cs, "height"),
            None => Dimension::length(bb.height.max(0.0)),
        };
        let flex_basis_dim = match cs.and_then(|s| s.value("flex-basis")) {
            Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("auto") => Dimension::auto(),
            Some(_) => px_or_pct(cs, "flex-basis"),
            None => Dimension::auto(),
        };
        let margin_side = |prop: &str, resolved: f32| -> LengthPercentageAuto {
            match cs.and_then(|s| s.value(prop)) {
                Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("auto") => {
                    LengthPercentageAuto::AUTO
                }
                _ => LengthPercentageAuto::length(resolved),
            }
        };

        let grid_col_span = cs.and_then(|s| s.value("grid-column")).and_then(|v| {
            if let Value::Keyword(k) = v {
                k.split_whitespace()
                    .skip_while(|&t| !t.eq_ignore_ascii_case("span"))
                    .nth(1)
                    .and_then(|n| n.parse::<u16>().ok())
            } else {
                None
            }
        });
        let grid_column = match grid_col_span {
            Some(sp) if sp > 1 => Line {
                start: GridPlacement::Auto,
                end: GridPlacement::Span(sp),
            },
            _ => Line::default(),
        };

        let inset_side = |prop: &str| -> LengthPercentageAuto {
            match cs.and_then(|s| s.value(prop)) {
                Some(Value::Length(n, crate::css::Unit::Percent)) => {
                    LengthPercentageAuto::percent(*n / 100.0)
                }
                Some(Value::Keyword(k)) if k.eq_ignore_ascii_case("auto") => {
                    LengthPercentageAuto::AUTO
                }
                Some(v) => LengthPercentageAuto::length(v.to_px()),
                None => LengthPercentageAuto::AUTO,
            }
        };

        let t_style = taffy::Style {
            position: if pos == Position::Absolute {
                taffy::Position::Absolute
            } else {
                taffy::Position::Relative
            },
            inset: Rect {
                left: inset_side("left"),
                right: inset_side("right"),
                top: inset_side("top"),
                bottom: inset_side("bottom"),
            },
            align_self: align_self_val(cs),
            size: Size {
                width: w_dim,
                height: h_dim,
            },
            flex_grow: grow,
            flex_shrink: shrink,
            flex_basis: flex_basis_dim,
            grid_column,
            margin: Rect {
                left: margin_side("margin-left", child_dim.margin.left),
                right: margin_side("margin-right", child_dim.margin.right),
                top: margin_side("margin-top", child_dim.margin.top),
                bottom: margin_side("margin-bottom", child_dim.margin.bottom),
            },
            ..Default::default()
        };
        if let Ok(nid) = tree.new_leaf(t_style) {
            child_nodes.push((idx, nid));
        }
    }

    let grid_cols = if is_grid {
        kw(style_node, "grid-template-columns")
            .map(|s| parse_grid_tracks_taffy(&s))
            .unwrap_or_else(|| vec![fr(1.0)])
    } else {
        Vec::new()
    };

    let root_style = taffy::Style {
        display: if is_grid {
            Display::Grid
        } else {
            Display::Flex
        },
        flex_direction: flex_dir(style_node),
        flex_wrap: flex_wrap_val(style_node),
        justify_content: justify_val(style_node),
        align_items: align_items_val(style_node),
        align_content: align_content_val(style_node),
        gap: Size {
            width: LengthPercentage::length(col_gap),
            height: LengthPercentage::length(row_gap),
        },
        grid_template_columns: grid_cols,
        size: Size {
            width: Dimension::length(container_w),
            height: container_h_opt
                .map(Dimension::length)
                .unwrap_or_else(Dimension::auto),
        },
        ..Default::default()
    };

    let taffy_children: Vec<NodeId> = child_nodes.iter().map(|&(_, nid)| nid).collect();
    if let Ok(root) = tree.new_with_children(root_style, &taffy_children) {
        let avail = Size {
            width: AvailableSpace::Definite(container_w),
            height: container_h_opt
                .map(AvailableSpace::Definite)
                .unwrap_or(AvailableSpace::MaxContent),
        };
        if tree.compute_layout(root, avail).is_ok() {
            for &(idx, nid) in &child_nodes {
                if let Ok(l) = tree.layout(nid) {
                    let cd = container.children[idx].dimensions;
                    let content_w = (l.size.width
                        - cd.border.left
                        - cd.border.right
                        - cd.padding.left
                        - cd.padding.right)
                        .max(0.0);
                    if (content_w - cd.content.width).abs() > 1.0 && content_w > 0.0 {
                        let mut sub_cb = container.dimensions;
                        sub_cb.content.width = l.size.width;
                        container.children[idx].layout_with_viewport(sub_cb, viewport);
                        if (container.children[idx].dimensions.content.width - content_w).abs()
                            > 0.5
                        {
                            container.children[idx].dimensions.content.width = content_w;
                        }
                    }
                    let cd_now = container.children[idx].dimensions;
                    let target_x = container.dimensions.content.x
                        + l.location.x
                        + cd_now.border.left
                        + cd_now.padding.left;
                    let target_y = container.dimensions.content.y
                        + l.location.y
                        + cd_now.border.top
                        + cd_now.padding.top;
                    let dx = target_x - cd_now.content.x;
                    let dy = target_y - cd_now.content.y;
                    container.children[idx].translate_x(dx);
                    container.children[idx].translate_y(dy);
                }
            }
            if let Ok(rl) = tree.layout(root) {
                container.dimensions.content.height =
                    container_h_opt.unwrap_or_else(|| rl.size.height.max(0.0));
            }
        }
    }
    container.calculate_block_height();
}
