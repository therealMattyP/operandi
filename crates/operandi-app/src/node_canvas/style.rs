//! The numbers a canvas is tuned by. The three editors that move onto the
//! canvas (rig Schematic, material Node View board, Node Material graph)
//! each use slightly different ones today; each keeps its own preset next
//! to its code (`rigging/`, `nodes/`), so their look doesn't change when
//! they move. The canvas itself names no editor. `Default` is a neutral
//! style for tests and new canvases.
use eframe::egui::Color32;

/// Smallest and largest zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ZoomLimits {
    pub min: f32,
    pub max: f32,
}

impl ZoomLimits {
    pub(crate) fn clamp(self, zoom: f32) -> f32 {
        zoom.clamp(self.min, self.max)
    }
}

/// How the page is tied to the panel. `screen = origin + pan + page * zoom`,
/// where the origin is:
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PanAnchor {
    /// the panel's top-left corner plus `inset` (the view stays put inside
    /// the panel when the panel moves);
    Panel { inset: [f32; 2] },
    /// the window's top-left corner (the view stays put on the screen, so
    /// it shifts inside a panel that moves).
    Screen,
}

/// How much room Fit leaves around the boxes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FitMargin {
    /// Shrink the panel by this many points on every side; bounds with no
    /// area leave the view as it is.
    ShrinkPanel(f32),
    /// Add this many page units to the bounds' width and height (each at
    /// least one unit).
    PadBounds(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FitStyle {
    pub margin: FitMargin,
    /// Fit's own zoom range (a fit shouldn't blow a single box up to the
    /// view's largest zoom).
    pub zoom: ZoomLimits,
}

/// How close the pointer must be to hit something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum HitRadius {
    /// Points on screen, whatever the zoom.
    Screen(f32),
    /// `base * max(zoom, min_zoom)` points: grows with the zoom but never
    /// gets smaller than at `min_zoom`.
    Scaled { base: f32, min_zoom: f32 },
}

impl HitRadius {
    pub(crate) fn at(self, zoom: f32) -> f32 {
        match self {
            Self::Screen(r) => r,
            Self::Scaled { base, min_zoom } => base * zoom.max(min_zoom),
        }
    }
}

/// How a stub is placed, which is also where it's hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StubStyle {
    /// A ring round the port itself (the Schematic, SC-14).
    Ring,
    /// A short tail out of the port, `length` page units long, ending in a
    /// ring (the board, NE-07).
    Tail { length: f32 },
}

/// How a stub's ring is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum StubRing {
    /// A ring this many points across, whatever the zoom.
    Fixed(f32),
    /// A ring of `radius` page units with a filled dot of `dot` page
    /// units in it (the board, NE-07).
    Scaled { radius: f32, dot: f32 },
    /// A ring `extra` points wider than its port's dot, drawn with the
    /// port, just before the dot, so its box doesn't cover it (the rig
    /// Schematic, SC-14; step 4, G6). Ring stubs only.
    AroundPort { extra: f32 },
}

/// Which colour a stub is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StubColour {
    /// The style's `stub` colour.
    Style,
    /// The colour of the wire it stands for: the model's wire between its
    /// port and the box it names (the board's stubs name the hidden box).
    Wire,
}

/// When the Delete and Backspace keys reach the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyFocus {
    /// Only while the pointer is over it.
    Hovered,
    /// While the pointer is over it or it has keyboard focus (the
    /// Schematic, which takes focus when clicked).
    HoveredOrFocused,
    /// While the pointer is over it, or it has keyboard focus (from Tab)
    /// and the pointer is over no floating window or menu (the Node View
    /// board, MN-08.2). Clicking doesn't take focus.
    HoveredOrFocusedOffAreas,
}

impl KeyFocus {
    /// Whether keys reach the canvas this frame.
    pub(crate) fn applies(self, hovered: bool, focused: bool, over_area: bool) -> bool {
        match self {
            Self::Hovered => hovered,
            Self::HoveredOrFocused => hovered || focused,
            Self::HoveredOrFocusedOffAreas => hovered || (focused && !over_area),
        }
    }
}

/// Which port a point hits when several are near it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PortPick {
    /// The nearest, of either side.
    Nearest,
    /// The first output within its radius, in box and port order; else
    /// the first input (the Node View board, D7).
    OutputsFirst,
    /// The last port within its radius, in box and port order, whatever
    /// its distance (the rig Schematic; step 4, G7).
    LastInReach,
}

/// How far a point is from a wire, for picking it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WirePick {
    /// To the nearest of the straight pieces along its curve.
    Segments,
    /// To the nearest of the sample points along its curve (the rig
    /// Schematic; step 4, G8).
    Samples,
}

/// Where a box's title sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TitleAt {
    /// Left, centred on the header band, the canvas's text pad in.
    HeaderCentre,
    /// Its top-left at the box's corner plus `inset` page units (the rig
    /// Schematic; step 4, G5).
    TopLeft { inset: [f32; 2] },
}

/// Where a drag is hit-tested, and where a moved box is grabbed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragHit {
    /// Where the button went down.
    Press,
    /// Where the pointer is when the drag starts, past egui's click
    /// distance (the Node View board, D8).
    Started,
}

/// How wide a wire is drawn, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WireWidth {
    Fixed(f32),
    /// `base * zoom`, but at least `min`.
    Scaled {
        base: f32,
        min: f32,
    },
    /// `base * zoom`, kept between `min` and `max` (the rig Schematic;
    /// step 4, G3).
    Clamped {
        base: f32,
        min: f32,
        max: f32,
    },
}

impl WireWidth {
    pub(crate) fn at(self, zoom: f32) -> f32 {
        match self {
            Self::Fixed(w) => w,
            Self::Scaled { base, min } => (base * zoom).max(min),
            Self::Clamped { base, min, max } => (base * zoom).clamp(min, max),
        }
    }
}

/// What text does when the zoom makes it smaller than `min` points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SmallText {
    /// Leave it out.
    Hide,
    /// Draw it at `min`.
    Clamp,
}

/// A text size: `size` page units, so `size * zoom` points, kept at most
/// `max` points; below `min` points it is hidden or held at `min`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextSize {
    pub size: f32,
    pub min: f32,
    pub max: f32,
    pub small: SmallText,
}

impl TextSize {
    /// The size in points at `zoom`, or `None` when it isn't drawn.
    pub(crate) fn at(self, zoom: f32) -> Option<f32> {
        let points = self.size * zoom;
        if points >= self.min {
            Some(points.min(self.max))
        } else {
            match self.small {
                SmallText::Hide => None,
                SmallText::Clamp => Some(self.min),
            }
        }
    }
}

/// Which corners of a box's header band are rounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeaderCorners {
    /// The top two, so the band meets the body square.
    Top,
    /// All four (the Node Material graph's look).
    All,
}

/// Colours and sizes the canvas draws with. Boxes, ports and wires bring
/// their own colours in the model; these are the canvas's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PaintStyle {
    /// `None` leaves the panel's own background.
    pub background: Option<Color32>,
    pub wire_width: WireWidth,
    /// Selected wires and boxes, and the wire being drawn.
    pub accent: Color32,
    /// The wire being drawn while it is over a port that refuses it.
    pub refused: Color32,
    /// Stub rings and tails (with `StubColour::Style`).
    pub stub: Color32,
    pub stub_ring: StubRing,
    pub stub_colour: StubColour,
    /// Port dots: `port_radius * zoom` points, at least `port_min`.
    pub port_radius: f32,
    /// Output dots' `port_radius`, when it differs from the inputs'.
    pub output_radius: Option<f32>,
    pub port_min: f32,
    /// Space between a port and its label, in page units.
    pub label_pad: f32,
    /// Port labels are left out below this zoom.
    pub label_min_zoom: f32,
    /// Box titles' text size.
    pub title: TextSize,
    pub title_at: TitleAt,
    /// Port labels' text size.
    pub label: TextSize,
    /// Port labels' colour; `None` uses the box's text colour.
    pub label_colour: Option<Color32>,
    /// Box corner rounding in page units.
    pub corner: f32,
    /// Which corners of a box's header band are rounded.
    pub header_corners: HeaderCorners,
    /// The wire being drawn is a curve like a finished wire (true) or a
    /// straight line (false).
    pub drag_curve: bool,
    /// The wire being drawn's width, when it differs from `wire_width`.
    pub drag_width: Option<WireWidth>,
    /// The wire being drawn goes under the wires and boxes instead of on
    /// top (the board).
    pub drag_under: bool,
    /// Each wire carries an arrowhead at its middle (NG-130a).
    pub wire_arrows: bool,
    /// Ports without a wire are drawn as hollow outlines (NG-111); off,
    /// every dot is filled.
    pub hollow_unwired: bool,
    /// The fill and border of label pills drawn outside a box (the port
    /// fan's, NG-94) and of the "+" buttons' pills (NG-115).
    pub pill_fill: Color32,
    pub pill_border: Color32,
    /// The text on those pills.
    pub pill_text: Color32,
    /// The card look (NG-90, Sylvain 2026-12-21); `None` keeps the plain
    /// look (the material board and the Node Material graph).
    pub card: Option<CardLook>,
}

/// The node graph mockup's card look (`mesh-stack-mockup.html`; Sylvain,
/// 2026-12-21, "mockup style"): nodes as cards with a soft shadow, a
/// header band with the family stripe down its left end and the title
/// after the icon; frames with a dashed border and their title in a chip
/// at the top-left; an optional dot grid. The sizes are the mockup's and
/// live in `paint_card.rs`; the colours here come from the level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CardLook {
    /// The nodes' soft drop shadow.
    pub shadow: Color32,
    /// The page's dot grid colour; `None` draws none.
    pub grid: Option<Color32>,
    /// A frame's title chip.
    pub chip: Color32,
    /// A frame's port banks, and the line along their inner side.
    pub bank_fill: Color32,
    pub bank_line: Color32,
    /// The count badge's pill and a frame's lead mark (`BoxLook::badge`,
    /// `BoxLook::lead`): marks, not the selection, so not the accent.
    pub mark: Color32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CanvasStyle {
    /// Wheel, pinch and drag zoom stay inside these.
    pub zoom: ZoomLimits,
    /// Apply wheel and pinch after the drag update so a simultaneous pan
    /// keeps the grabbed page point under the cursor.
    pub wheel_zoom_after_drag: bool,
    pub fit: FitStyle,
    pub anchor: PanAnchor,
    pub input_hit: HitRadius,
    pub output_hit: HitRadius,
    pub port_pick: PortPick,
    pub drag_hit: DragHit,
    /// Drags with the middle and secondary buttons move boxes and draw
    /// wires as the primary does, instead of always panning (the board,
    /// D1).
    pub edit_any_button: bool,
    /// A wire lands only on a port on the other side than the one it was
    /// drawn from (the board: wires start at either end, NG-180, and a
    /// lifted wire let go on its own output still disconnects, D2).
    pub drops_other_side: bool,
    /// A wire's curve leaves its port horizontally by half the distance
    /// between its ends, but at least this many page units.
    pub wire_spread: f32,
    /// Screen points from a wire's curve that still hit it.
    pub wire_hit: f32,
    pub wire_pick: WirePick,
    pub stub: StubStyle,
    pub stub_hit: HitRadius,
    pub keys: KeyFocus,
    /// Escape cancels a drag. Off for every editor today; turning it on
    /// is a behaviour change that waits for the maintainer.
    pub escape_cancels: bool,
    /// While a box is dragged the canvas draws it (and its wires) where
    /// the pointer has taken it, so the level may apply the move only on
    /// `MoveEnded`.
    pub preview_move: bool,
    /// Dragging a selected box moves every selected box; Shift+drag also
    /// moves the boxes it feeds, Cmd+Shift+drag those that feed it
    /// (NG-210, NG-210a). Off: only the box under the pointer moves.
    pub group_moves: bool,
    /// Why no node here moves (a read-only level): a drag on one reports
    /// `CanvasEvent::Refused` with it instead of panning the view.
    pub locked_drag: Option<&'static str>,
    /// A middle-button drag the navigation leaves free draws the cut line
    /// (NG-184a) instead of panning.
    pub middle_cuts: bool,
    /// A trackpad's two-finger scroll pans and only a mouse wheel zooms
    /// (NG-150). Off: any scroll zooms.
    pub swipe_pans: bool,
    /// Which way data flows (NG-44, NG-71): the fixed sides of expanded
    /// boxes' fans and stubs, and which side wins near a diagonal.
    pub orientation: super::dots::Orientation,
    /// Hovering a compact box shows its port fan (NG-78).
    pub port_fan: bool,
    pub paint: PaintStyle,
}

/// Zoom range every editor uses today (SC-65 and the Node View's own).
const ZOOM_LIMITS: ZoomLimits = ZoomLimits { min: 0.1, max: 3. };
/// Fit's zoom range and padding: the Node Material graph's first-show fit.
const FIT: FitStyle = FitStyle {
    margin: FitMargin::PadBounds(80.),
    zoom: ZoomLimits { min: 0.2, max: 1.5 },
};
/// The Schematic's port hover radius, in points.
const PORT_HIT: f32 = 7.;
/// The Node View's minimum curve spread, in page units.
const WIRE_SPREAD: f32 = 30.;
/// The Schematic's wire hover distance, in points.
const WIRE_HIT: f32 = 10.;
/// The Node View's stub hover radius, in points.
const STUB_HIT: f32 = 8.;
/// Stub ring radius for tests and new canvases, in points.
const STUB_RING: f32 = 5.;
/// Space between a port and its label for tests and new canvases, in
/// page units.
const TEXT_PAD: f32 = 6.;
/// Title and label text for tests and new canvases: 12 page units,
/// left out below 6 points.
const TEXT: TextSize = TextSize {
    size: 12.,
    min: 6.,
    max: f32::INFINITY,
    small: SmallText::Hide,
};
/// A neutral dark look for tests and new canvases.
const PAINT: PaintStyle = PaintStyle {
    background: Some(Color32::from_gray(32)),
    wire_width: WireWidth::Fixed(2.),
    accent: Color32::from_rgb(240, 170, 40),
    refused: Color32::from_rgb(220, 70, 60),
    stub: Color32::from_gray(160),
    stub_ring: StubRing::Fixed(STUB_RING),
    stub_colour: StubColour::Style,
    port_radius: 4.,
    output_radius: None,
    port_min: 2.,
    label_pad: TEXT_PAD,
    label_min_zoom: 0.5,
    title: TEXT,
    title_at: TitleAt::HeaderCentre,
    label: TEXT,
    label_colour: None,
    corner: 4.,
    header_corners: HeaderCorners::Top,
    drag_curve: true,
    drag_width: None,
    drag_under: false,
    wire_arrows: false,
    hollow_unwired: false,
    pill_fill: Color32::from_gray(24),
    pill_border: Color32::from_gray(90),
    pill_text: Color32::from_gray(214),
    card: None,
};

impl Default for CanvasStyle {
    fn default() -> Self {
        Self {
            zoom: ZOOM_LIMITS,
            wheel_zoom_after_drag: false,
            fit: FIT,
            anchor: PanAnchor::Panel { inset: [0., 0.] },
            input_hit: HitRadius::Screen(PORT_HIT),
            output_hit: HitRadius::Screen(PORT_HIT),
            port_pick: PortPick::Nearest,
            drag_hit: DragHit::Press,
            edit_any_button: false,
            drops_other_side: false,
            wire_spread: WIRE_SPREAD,
            wire_hit: WIRE_HIT,
            wire_pick: WirePick::Segments,
            stub: StubStyle::Ring,
            stub_hit: HitRadius::Screen(STUB_HIT),
            keys: KeyFocus::Hovered,
            escape_cancels: false,
            preview_move: false,
            group_moves: false,
            locked_drag: None,
            middle_cuts: false,
            swipe_pans: false,
            orientation: super::dots::Orientation::Horizontal,
            port_fan: false,
            paint: PAINT,
        }
    }
}
