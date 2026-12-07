//! The drawing of a machine as a standalone SVG document, cropped to its content, in a light theme: UML's notation
//! for state machines, with the places and colors of its layout file (`geometry.rs` works out what goes where).

use crate::format::{Problem, read_machine};
use crate::geometry::{
    Anchor, Diagram, LABEL_LINE_HEIGHT, LINE_HEIGHT, NAME_HEIGHT, comment_lines, item_color, label_line_y, label_pos,
    r1, shown, transition_label_items,
};
use crate::json;
use crate::layout::{Layout, RegionLayout, Xy, read_layout};
use crate::model::{FsmModel, VertexType};

const CSS: &str = r#"
text{font-family:-apple-system,"Segoe UI",Helvetica,Arial,sans-serif;fill:#1f1f1f;font-size:12px}
.shape{fill:#fdfdfd;stroke:#333;stroke-width:1.4}
.fill{fill:#333}
.stroke{fill:none;stroke:#333;stroke-width:1.6}
.sep{stroke:#333;stroke-width:1;opacity:.8}
.sep.dashed{stroke-dasharray:7 4}
.name{font-weight:600}
.activity,.tlabel{font-size:11px}
.stereo,.region-name{font-size:10px;font-style:italic;opacity:.8}
.invariant{font-size:11px;font-style:italic}
.glyph{font-size:11px;font-weight:700}
.v-comment .shape{fill:#fbf3cf}
.v-comment text{font-size:11px}
.hit{fill:transparent}
.anchor{fill:none;stroke:#333;stroke-width:1;stroke-dasharray:4 3;opacity:.7}
.line,.arrow{fill:none;stroke:#333;stroke-width:1.3;stroke-linejoin:round}
.dangling{fill:#fff;stroke:#c00;stroke-width:1.4}
.tlabel{paint-order:stroke;stroke:#fff;stroke-width:4px;stroke-linejoin:round}"#;

/// Fill of a state (`.shape` in the style sheet).
const STATE_FILL: &str = "#fdfdfd";

/// Reads a machine's two files and draws it: the model file's problems when it can't be read. A layout file that
/// can't be used is left out (every element placed automatically), as are its entries that match nothing.
pub fn draw(model_text: &str, layout_text: Option<&str>) -> Result<String, Vec<Problem>> {
    let read = read_machine(model_text)?;
    let layout = read_layout(&read.model, layout_text);
    Ok(svg(&read.model, &layout))
}

/// The largest side of a PNG image, in pixels.
#[cfg(feature = "png")]
const PNG_MAX_SIDE: f32 = 16384.0;

/// The font of PNG images: regular, bold and italic (fonts/README.md).
#[cfg(feature = "png")]
const PNG_FONTS: [&[u8]; 3] = [
    include_bytes!("../fonts/FsmSans-Regular.ttf"),
    include_bytes!("../fonts/FsmSans-Bold.ttf"),
    include_bytes!("../fonts/FsmSans-Italic.ttf"),
];

#[cfg(feature = "png")]
const PNG_FONT_FAMILY: &str = "Fsm Sans";

/// An SVG document (`svg`'s) as a PNG image: twice its size (less for a very large drawing, at most 16384 pixels a
/// side), every text in the bundled font, whatever the families the SVG names, so that the image is the same on every
/// computer; a character the font lacks comes from the system's fonts (none in WebAssembly). Feature `png`.
#[cfg(feature = "png")]
pub fn png(svg: &str) -> Result<Vec<u8>, String> {
    use resvg::usvg::{FontFamily, FontStyle, fontdb};
    let mut options = resvg::usvg::Options::default();
    let db = options.fontdb_mut();
    for font in PNG_FONTS {
        db.load_font_data(font.to_vec());
    }
    #[cfg(not(target_arch = "wasm32"))]
    db.load_system_fonts();
    // A text's characters the font lacks are in `tspan`s naming the system's font that has them
    // (`with_fallback_fonts`), not left to resvg: it would draw the whole text in that font when that font has all
    // of its characters (a Chinese or emoji font has Latin letters too).
    let svg = with_fallback_fonts(svg, db);
    options.font_resolver.select_font = Box::new(|font, db| {
        let weight = fontdb::Weight(font.weight());
        let style = if font.style() == FontStyle::Normal { fontdb::Style::Normal } else { fontdb::Style::Italic };
        let query = |family: &str| {
            db.query(&fontdb::Query {
                families: &[fontdb::Family::Name(family)],
                weight,
                stretch: fontdb::Stretch::Normal,
                style,
            })
        };
        let fallback = match font.families().first() {
            Some(FontFamily::Named(name)) => name.strip_prefix(FALLBACK_FAMILY).and_then(|i| i.parse::<usize>().ok()),
            _ => None,
        };
        match fallback.and_then(|i| db.faces().nth(i)) {
            Some(face) => query(&face.families[0].0).or(Some(face.id)),
            None => query(PNG_FONT_FAMILY),
        }
    });
    options.font_resolver.select_fallback = Box::new(|_, _, _| None);
    let tree = resvg::usvg::Tree::from_str(&svg, &options).map_err(|e| e.to_string())?;
    let size = tree.size();
    let scale = (PNG_MAX_SIDE / size.width().max(size.height())).min(2.0);
    let w = ((size.width() * scale).round() as u32).max(1);
    let h = ((size.height() * scale).round() as u32).max(1);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("the image is too large")?;
    let transform = resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

/// The font family naming, in `with_fallback_fonts`' `tspan`s, the font database's face of the number after it.
#[cfg(feature = "png")]
const FALLBACK_FAMILY: &str = "fsm-fallback-";

/// The SVG document with each run of a text's characters the bundled font lacks in a `tspan` naming the first of the
/// system's fonts that has them (by `FALLBACK_FAMILY`), a run going on in its font while that font has the next
/// character the bundled font lacks (marks, joiners, variation selectors); a character no font has stays in the
/// bundled font. Not macOS's LastResort, whose glyphs are boxes showing the character's block.
#[cfg(feature = "png")]
fn with_fallback_fonts(svg: &str, db: &resvg::usvg::fontdb::Database) -> String {
    use resvg::usvg::fontdb;
    use std::collections::HashMap;
    let has = |id: fontdb::ID, c: char| {
        db.with_face_data(id, |data, index| {
            let font = skrifa::FontRef::from_index(data, index).ok()?;
            skrifa::MetadataProvider::charmap(&font).map(c)
        })
        .flatten()
        .is_some()
    };
    let Some(own) =
        db.query(&fontdb::Query { families: &[fontdb::Family::Name(PNG_FONT_FAMILY)], ..Default::default() })
    else {
        return svg.to_string();
    };
    let others: Vec<(usize, fontdb::ID)> = db
        .faces()
        .enumerate()
        .filter(|(_, f)| f.post_script_name != "LastResort" && f.families.iter().all(|(n, _)| n != PNG_FONT_FAMILY))
        .map(|(i, f)| (i, f.id))
        .collect();
    let mut own_has: HashMap<char, bool> = HashMap::new();
    let mut first_with: HashMap<char, Option<usize>> = HashMap::new();
    // The face (its number) a character is drawn with, after one drawn with `current` (None: the bundled font).
    let mut font_of = |c: char, current: Option<usize>| -> Option<usize> {
        if *own_has.entry(c).or_insert_with(|| has(own, c)) {
            return None;
        }
        if let Some(i) = current
            && others.iter().any(|&(j, id)| j == i && has(id, c))
        {
            return Some(i);
        }
        *first_with.entry(c).or_insert_with(|| others.iter().find(|&&(_, id)| has(id, c)).map(|&(i, _)| i))
    };
    let mut out = String::with_capacity(svg.len());
    let mut texts = 0;
    let mut rest = svg;
    while let Some(lt) = rest.find('<') {
        let data = &rest[..lt];
        if texts == 0 {
            out += data;
        } else {
            let mut current = None;
            let mut chars = data.char_indices().peekable();
            while let Some((start, c)) = chars.next() {
                // An entity (`&amp;`) is ASCII: the bundled font's.
                let (end, font) = if c == '&' {
                    let end = data[start..].find(';').map_or(data.len(), |e| start + e + 1);
                    while chars.next_if(|&(i, _)| i < end).is_some() {}
                    (end, None)
                } else {
                    (start + c.len_utf8(), font_of(c, current))
                };
                if font != current {
                    if current.is_some() {
                        out += "</tspan>";
                    }
                    if let Some(i) = font {
                        out += &format!("<tspan style=\"font-family:'{FALLBACK_FAMILY}{i}'\">");
                    }
                    current = font;
                }
                out += &data[start..end];
            }
            if current.is_some() {
                out += "</tspan>";
            }
        }
        let gt = rest[lt..].find('>').map_or(rest.len(), |g| lt + g + 1);
        let tag = &rest[lt..gt];
        let name = tag[1..].split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
        if name == "text" && !tag.ends_with("/>") {
            texts += 1;
        } else if tag.starts_with("</text") && texts > 0 {
            texts -= 1;
        }
        out += tag;
        rest = &rest[gt..];
    }
    out += rest;
    out
}

/// The SVG document of a machine with its layout.
pub fn svg(model: &FsmModel, layout: &Layout) -> String {
    let d = Diagram::new(model, layout);
    let b = d.content_bounds();
    let pad = 20.0;
    let (x, y, w, h) = (r1(b.x - pad), r1(b.y - pad), r1(b.w + pad * 2.0), r1(b.h + pad * 2.0));
    let mut out = String::new();
    out += "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n";
    out += &format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" width=\"{}\" height=\"{}\">\n",
        f(x),
        f(y),
        f(w),
        f(h),
        f((b.w + pad * 2.0).ceil()),
        f((b.h + pad * 2.0).ceil())
    );
    let title = if model.name.is_empty() { "State machine" } else { &model.name };
    out += &format!("<title>{}</title>\n", esc(title));
    out += &format!("<style>{CSS}</style>\n");
    out += &format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#fff\"/>\n", f(x), f(y), f(w), f(h));
    let order = d.drawing_order();
    let mut fills = 0;
    for &v in &order {
        vertex(&mut out, &d, v, &mut fills);
    }
    for &v in order.iter().filter(|&&v| model.vertices[v].vtype == VertexType::Comment) {
        for (from, to) in d.anchor_lines(v) {
            out += &format!(
                "<line class=\"anchor\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/>",
                f1(from.x),
                f1(from.y),
                f1(to.x),
                f1(to.y)
            );
        }
    }
    for ti in 0..model.transitions.len() {
        transition(&mut out, &d, ti);
    }
    out += "\n</svg>\n";
    out
}

/// A number as JavaScript writes it (`String(n)`); 0 for one that isn't finite.
fn f(n: f64) -> String {
    if n.is_finite() { json::number(n) } else { "0".to_string() }
}

fn f1(n: f64) -> String {
    f(r1(n))
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// A style attribute with the given declarations (None and empty ones skipped), or nothing.
fn style(decls: &[Option<String>]) -> String {
    let d: Vec<&str> = decls.iter().flatten().map(String::as_str).filter(|s| !s.is_empty()).collect();
    if d.is_empty() { String::new() } else { format!(" style=\"{}\"", d.join(";")) }
}

fn text(x: f64, y: f64, cls: &str, text: &str, anchor: &str, color: &Option<String>) -> String {
    format!(
        "<text class=\"{cls}\" x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\"{}>{}</text>",
        f1(x),
        f1(y),
        style(&[color.as_ref().map(|c| format!("fill:{c}"))]),
        esc(text)
    )
}

fn cross(cx: f64, cy: f64, k: f64, style: &str) -> String {
    format!(
        "<path class=\"stroke\" d=\"M{},{} L{},{} M{},{} L{},{}\"{style}/>",
        f(cx - k),
        f(cy - k),
        f(cx + k),
        f(cy + k),
        f(cx + k),
        f(cy - k),
        f(cx - k),
        f(cy + k)
    )
}

/// The fill of a colored shape: a light tint of its color over the shape's background (#fdfdfd).
fn tint(c: &str) -> String {
    let mix = |i: usize| {
        let v = u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64;
        format!("{:02x}", (v * 0.16 + 253.0 * 0.84 + 0.5).floor() as u32)
    };
    format!("#{}{}{}", mix(1), mix(3), mix(5))
}

/// What a submachine state shows after its name: the machine's name, which is its file's.
fn machine_label(href: &str) -> &str {
    let file = href.rsplit('/').next().unwrap_or(href);
    file.strip_suffix(".fsm").unwrap_or(file)
}

fn vertex(out: &mut String, d: &Diagram, vi: usize, fills: &mut usize) {
    let model = d.model;
    let v = &model.vertices[vi];
    let p = d.place(vi);
    let (x, y, w, h) = (p.x, p.y, p.w, p.h);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let r = w.min(h) / 2.0;
    out.push_str(&format!("<g class=\"vertex v-{}\">", v.vtype.as_str()));
    // An initial or history pseudostate's color is its transition's.
    let c = d.color_of(vi);
    let shape_st = match &c {
        Some(c) => style(&[Some(format!("fill:{}", tint(c))), Some(format!("stroke:{c}"))]),
        None => String::new(),
    };
    let fill_st = match &c {
        Some(c) => style(&[Some(format!("fill:{c}"))]),
        None => String::new(),
    };
    let stroke_st =
        |width: &str| style(&[c.as_ref().map(|c| format!("stroke:{c}")), Some(format!("stroke-width:{width}"))]);
    let sep_st = match &c {
        Some(c) => style(&[Some(format!("stroke:{c}"))]),
        None => String::new(),
    };
    match v.vtype {
        VertexType::State => {
            let lines = d.activity_rows(vi);
            let regions = d.region_rects(vi);
            let mut st = shape_st.clone();
            if !regions.is_empty() {
                // A composite state: its color tints the header, its background color the regions.
                let bg = item_color(&None, &p.item_colors, "background");
                let head = c.as_deref().map(tint).unwrap_or(STATE_FILL.to_string());
                let body = bg.as_deref().map(tint).unwrap_or(STATE_FILL.to_string());
                if head != body {
                    *fills += 1;
                    let id = format!("fsm-fill-{fills}");
                    let at = f(((regions[0].rect.y - y) / h * 10000.0 + 0.5).floor() / 10000.0);
                    out.push_str(&format!(
                        "<defs><linearGradient id=\"{id}\" x1=\"0\" y1=\"0\" x2=\"0\" y2=\"1\"><stop offset=\"{at}\" style=\"stop-color:{head}\"/><stop offset=\"{at}\" style=\"stop-color:{body}\"/></linearGradient></defs>"
                    ));
                    st = style(&[Some(format!("fill:url(#{id})")), c.as_ref().map(|c| format!("stroke:{c}"))]);
                }
            }
            out.push_str(&format!(
                "<rect class=\"shape\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"10\"{st}/>",
                f(x),
                f(y),
                f(w),
                f(h)
            ));
            let submachine = v.submachine.as_deref().filter(|s| !s.is_empty());
            let title = match submachine {
                Some(s) => format!("{} : {}", shown(&v.name), machine_label(s)),
                None => shown(&v.name).to_string(),
            };
            let centered = regions.is_empty() && lines.is_empty();
            let inv = d.invariant_inside(vi);
            let inv_text = if inv { format!("[{}]", v.invariant) } else { String::new() };
            let inv_color = item_color(&p.color, &p.item_colors, "invariant");
            // Centered, the name (and its stereotype) move up to make room for the invariant under it.
            let up = if centered && inv { 6.0 } else { 0.0 };
            let mut ty = y + 16.0;
            let stereo = !v.stereotype.is_empty();
            if stereo {
                let sy = if centered { y + h / 2.0 - 4.0 - up } else { y + 13.0 };
                out.push_str(&text(cx, sy, "stereo", &format!("«{}»", v.stereotype), "middle", &c));
                ty += 12.0;
            }
            if centered {
                let ny = y + h / 2.0 + if stereo { 10.0 } else { 4.0 } - up;
                out.push_str(&text(cx, ny, "name", &title, "middle", &c));
                if inv {
                    out.push_str(&text(cx, ny + 12.0, "invariant", &inv_text, "middle", &inv_color));
                }
            } else {
                out.push_str(&text(cx, ty, "name", &title, "middle", &c));
                if inv {
                    out.push_str(&text(cx, ty + 12.0, "invariant", &inv_text, "middle", &inv_color));
                }
                let mut ly = y + NAME_HEIGHT + if stereo { 12.0 } else { 0.0 } + if inv { 12.0 } else { 0.0 };
                if !lines.is_empty() {
                    out.push_str(&format!(
                        "<line class=\"sep\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{sep_st}/>",
                        f(x),
                        f(ly),
                        f(x + w),
                        f(ly)
                    ));
                    for (l, lc) in &lines {
                        ly += LINE_HEIGHT;
                        out.push_str(&text(x + 8.0, ly, "activity", l, "start", lc));
                    }
                }
            }
            if !regions.is_empty() {
                let top = regions[0].rect.y;
                out.push_str(&format!(
                    "<line class=\"sep\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{sep_st}/>",
                    f(x),
                    f1(top),
                    f(x + w),
                    f1(top)
                ));
                for (i, region) in regions.iter().enumerate() {
                    let rr = region.rect;
                    if i > 0 {
                        let (x2, y2) = if p.region_layout == Some(RegionLayout::Horizontal) {
                            (rr.x, rr.y + rr.h)
                        } else {
                            (rr.x + rr.w, rr.y)
                        };
                        out.push_str(&format!(
                            "<line class=\"sep dashed\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{sep_st}/>",
                            f1(rr.x),
                            f1(rr.y),
                            f1(x2),
                            f1(y2)
                        ));
                    }
                    if !shown(&region.name).is_empty() && regions.len() > 1 {
                        out.push_str(&text(rr.x + 6.0, rr.y + 12.0, "region-name", &region.name, "start", &c));
                    }
                }
            }
            if submachine.is_some() {
                let (gx, gy) = (x + w - 26.0, y + h - 14.0);
                let glyph = stroke_st("1.2");
                out.push_str(&format!(
                    "<rect class=\"stroke\" x=\"{}\" y=\"{}\" width=\"8\" height=\"6\" rx=\"2\"{glyph}/>",
                    f(gx),
                    f(gy)
                ));
                out.push_str(&format!(
                    "<rect class=\"stroke\" x=\"{}\" y=\"{}\" width=\"8\" height=\"6\" rx=\"2\"{glyph}/>",
                    f(gx + 13.0),
                    f(gy)
                ));
                out.push_str(&format!(
                    "<line class=\"stroke\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"{glyph}/>",
                    f(gx + 8.0),
                    f(gy + 3.0),
                    f(gx + 13.0),
                    f(gy + 3.0)
                ));
            }
            if !v.invariant.is_empty() && !inv {
                out.push_str(&text(x + 4.0, y + h + 14.0, "invariant", &format!("{{{}}}", v.invariant), "start", &inv_color));
            }
        }
        VertexType::Final => out.push_str(&format!(
            "<circle class=\"shape\" cx=\"{}\" cy=\"{}\" r=\"{}\"{shape_st}/><circle class=\"fill\" cx=\"{}\" cy=\"{}\" r=\"{}\"{fill_st}/>",
            f(cx),
            f(cy),
            f(r),
            f(cx),
            f(cy),
            f((r - 5.0).max(2.0))
        )),
        VertexType::Initial | VertexType::Junction => {
            out.push_str(&format!("<circle class=\"fill\" cx=\"{}\" cy=\"{}\" r=\"{}\"{fill_st}/>", f(cx), f(cy), f(r)))
        }
        VertexType::ShallowHistory | VertexType::DeepHistory => {
            out.push_str(&format!("<circle class=\"shape\" cx=\"{}\" cy=\"{}\" r=\"{}\"{shape_st}/>", f(cx), f(cy), f(r)));
            let glyph = if v.vtype == VertexType::DeepHistory { "H*" } else { "H" };
            out.push_str(&text(cx, cy + 4.0, "glyph", glyph, "middle", &c));
        }
        VertexType::Choice => out.push_str(&format!(
            "<path class=\"shape\" d=\"M{},{} L{},{} L{},{} L{},{} Z\"{shape_st}/>",
            f(cx),
            f(y),
            f(x + w),
            f(cy),
            f(cx),
            f(y + h),
            f(x),
            f(cy)
        )),
        VertexType::Fork | VertexType::Join => out.push_str(&format!(
            "<rect class=\"fill\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"1\"{fill_st}/>",
            f(x),
            f(y),
            f(w),
            f(h)
        )),
        VertexType::ConnectionPointRef | VertexType::EntryPoint | VertexType::ExitPoint => {
            out.push_str(&format!("<circle class=\"shape\" cx=\"{}\" cy=\"{}\" r=\"{}\"{shape_st}/>", f(cx), f(cy), f(r)));
            if v.vtype == VertexType::ExitPoint || d.is_exit_ref(vi) {
                out.push_str(&cross(cx, cy, r * 0.62, &stroke_st("1.3")));
            }
        }
        VertexType::Terminate => {
            out.push_str(&format!(
                "<rect class=\"hit\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>",
                f(x),
                f(y),
                f(w),
                f(h)
            ));
            out.push_str(&format!(
                "<path class=\"stroke\" d=\"M{},{} L{},{} M{},{} L{},{}\"{}/>",
                f(x),
                f(y),
                f(x + w),
                f(y + h),
                f(x + w),
                f(y),
                f(x),
                f(y + h),
                stroke_st("2")
            ));
        }
        VertexType::Comment => {
            let fold = 12.0;
            out.push_str(&format!(
                "<path class=\"shape\" d=\"M{},{} H{} L{},{} V{} H{} Z\"{shape_st}/>",
                f(x),
                f(y),
                f(x + w - fold),
                f(x + w),
                f(y + fold),
                f(y + h),
                f(x)
            ));
            out.push_str(&format!(
                "<path class=\"stroke\" d=\"M{},{} V{} H{}\"{}/>",
                f(x + w - fold),
                f(y),
                f(y + fold),
                f(x + w),
                stroke_st("1")
            ));
            for (i, line) in comment_lines(&v.text, w - 16.0).iter().enumerate() {
                if 16.0 + i as f64 * 14.0 < h {
                    out.push_str(&text(x + 8.0, y + 17.0 + i as f64 * 14.0, "", line, "start", &c));
                }
            }
        }
    }
    let caption = if v.vtype == VertexType::ConnectionPointRef {
        shown(if v.point_ref.is_empty() { "?" } else { &v.point_ref })
    } else {
        shown(&v.name)
    };
    if !caption.is_empty() && v.vtype != VertexType::State && v.vtype != VertexType::Comment {
        let below = if matches!(v.vtype, VertexType::Fork | VertexType::Join) { y + h + 13.0 } else { y + h + 12.0 };
        out.push_str(&text(cx, below, "activity", caption, "middle", &c));
    }
    out.push_str("</g>");
}

/// The two side points of an arrow head at `b`, for a line coming from `a`.
fn arrow_head(a: Xy, b: Xy) -> (Xy, Xy) {
    let ang = (b.y - a.y).atan2(b.x - a.x);
    let (l, w) = (10.0, 0.42);
    (
        Xy { x: b.x - l * (ang - w).cos(), y: b.y - l * (ang - w).sin() },
        Xy { x: b.x - l * (ang + w).cos(), y: b.y - l * (ang + w).sin() },
    )
}

fn transition(out: &mut String, d: &Diagram, ti: usize) {
    let t = &d.model.transitions[ti];
    if !d.is_drawn(t) {
        return;
    }
    let Some(pts) = d.route(ti) else { return };
    let tl = &d.layout.transitions[ti];
    let path: Vec<String> = pts.iter().map(|p| format!("{},{}", f1(p.x), f1(p.y))).collect();
    out.push_str("<g class=\"transition\">");
    let line_st = match &tl.color {
        Some(c) => style(&[Some(format!("stroke:{c}"))]),
        None => String::new(),
    };
    out.push_str(&format!("<path class=\"line\" d=\"M{}\"{line_st}/>", path.join(" L")));
    let b = pts[pts.len() - 1];
    if d.is_dangling(t) {
        // The target names nothing: a marker instead of an arrow head.
        out.push_str(&format!(
            "<circle class=\"dangling\" cx=\"{}\" cy=\"{}\" r=\"6\"/><path class=\"dangling\" d=\"M{},{} L{},{} M{},{} L{},{}\"/>",
            f1(b.x),
            f1(b.y),
            f1(b.x - 3.0),
            f1(b.y - 3.0),
            f1(b.x + 3.0),
            f1(b.y + 3.0),
            f1(b.x + 3.0),
            f1(b.y - 3.0),
            f1(b.x - 3.0),
            f1(b.y + 3.0)
        ));
    } else {
        let (p1, p2) = arrow_head(pts[pts.len() - 2], b);
        out.push_str(&format!(
            "<path class=\"arrow\" d=\"M{},{} L{},{} L{},{}\"{line_st}/>",
            f1(p1.x),
            f1(p1.y),
            f1(b.x),
            f1(b.y),
            f1(p2.x),
            f1(p2.y)
        ));
    }
    let lines = transition_label_items(d.model, t);
    if !lines.is_empty() {
        let lp = label_pos(tl.label, &pts);
        let anchor = match lp.anchor {
            Anchor::End => "end",
            Anchor::Start => "start",
            Anchor::Middle => "middle",
        };
        out.push_str(&format!(
            "<text class=\"tlabel\" x=\"{}\" y=\"{}\" text-anchor=\"{anchor}\">",
            f1(lp.x),
            f1(label_line_y(lp, 0, lines.len()))
        ));
        for (i, (key, l)) in lines.iter().enumerate() {
            let lc = item_color(&tl.color, &tl.item_colors, key);
            let dy = if i > 0 { f1(LABEL_LINE_HEIGHT) } else { "0".to_string() };
            out.push_str(&format!(
                "<tspan x=\"{}\" dy=\"{dy}\"{}>{}</tspan>",
                f1(lp.x),
                style(&[lc.map(|c| format!("fill:{c}"))]),
                esc(l)
            ));
        }
        out.push_str("</text>");
    }
    out.push_str("</g>");
}

#[cfg(all(test, feature = "png"))]
mod tests {
    /// Text in families a computer has or not, bold and italic too: drawn, and in the bundled font, as when it is
    /// named.
    #[test]
    fn png_draws_text_in_its_font() {
        let svg = |family: &str| {
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><rect width="120" height="40" fill="#fff"/>
<text x="4" y="16" font-family="{family}" font-size="12">«Idle» é Ωж</text>
<text x="4" y="34" font-family="{family}" font-size="12" font-weight="600" font-style="italic">Bold</text></svg>"##
            )
        };
        let png = super::png(&svg("Fsm Sans")).unwrap();
        for family in ["No Such Font", "-apple-system,&quot;Segoe UI&quot;,Helvetica,Arial,sans-serif", "serif"] {
            assert!(super::png(&svg(family)).unwrap() == png, "{family}");
        }
        let image = resvg::tiny_skia::Pixmap::decode_png(&png).unwrap();
        assert_eq!((image.width(), image.height()), (240, 80));
        let dark = |y0: u32, y1: u32| {
            (y0..y1)
                .flat_map(|y| (0..240).map(move |x| (x, y)))
                .filter(|&(x, y)| image.pixel(x, y).unwrap().red() < 128)
                .count()
        };
        assert!(dark(0, 40) > 50, "the first line drawn");
        assert!(dark(40, 80) > 50, "the second line drawn");
    }

    /// A character the bundled font lacks leaves the rest of the text in it, even when the system's font that has the
    /// character has the others too (an emoji font, a Chinese font).
    #[test]
    fn png_falls_back_for_one_character_only() {
        let pixels = |text: &str| {
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="20"><rect width="120" height="20" fill="#fff"/><text x="4" y="14" font-size="12">Idle {text}</text></svg>"##
            );
            let image = resvg::tiny_skia::Pixmap::decode_png(&super::png(&svg).unwrap()).unwrap();
            (0..40)
                .flat_map(|y| (0..50).map(move |x| (x, y)))
                .map(|(x, y)| image.pixel(x, y).unwrap())
                .collect::<Vec<_>>()
        };
        for text in ["\u{1F642}", "空闲", "空闲 Idle"] {
            assert!(pixels(text) == pixels(""), "\"Idle\" drawn alike, with {text} after it or not");
        }
    }
}
