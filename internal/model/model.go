package model

// Rect is an axis-aligned bounding box in canvas coordinates.
type Rect struct {
	X float64 `json:"x"`
	Y float64 `json:"y"`
	W float64 `json:"w"`
	H float64 `json:"h"`
}

func (r Rect) Right() float64  { return r.X + r.W }
func (r Rect) Bottom() float64 { return r.Y + r.H }
func (r Rect) CX() float64     { return r.X + r.W/2 }
func (r Rect) CY() float64     { return r.Y + r.H/2 }

// ShapeKind determines rendering and anchor geometry.
type ShapeKind string

// Side is which border an edge attaches to.
type Side string

const (
	SideTop    Side = "top"
	SideRight  Side = "right"
	SideBottom Side = "bottom"
	SideLeft   Side = "left"
	SideAuto   Side = "auto"
)

// LayoutMode controls placement strategy.
type LayoutMode string

const (
	LayoutAuto   LayoutMode = "auto"
	LayoutFree   LayoutMode = "free"
	LayoutHybrid LayoutMode = "hybrid"
)

// RenderStyle selects sketch vs polished output.
type RenderStyle string

const (
	StyleSketch   RenderStyle = "sketch"
	StylePolished RenderStyle = "polished"
)

// ThemeConfig controls colors, dark mode, transparency, and CSS/SVG variables.
type ThemeConfig struct {
	Mode        string            `json:"mode,omitempty"`        // light | dark
	Transparent bool              `json:"transparent,omitempty"` // canvas/slide background
	Vars        map[string]string `json:"vars,omitempty"`        // e.g. background, foreground, card
}

// InteriorLayout is the snapped icon+label grid inside a shape (pipeline/engine SoT).
type InteriorLayout struct {
	IconX, IconY float64
	IconSize     float64
	FontSize     float64
	SubtitleSize float64
	TitleX       float64
	TitleStartY  float64
	TitleLineH   float64
	TitleLines   int
	SubtitleX    float64
	SubtitleY    float64
	HasSubtitle  bool
	TopAlign     bool
	InlineIcon   bool
	MinW         float64
	MinH         float64
	WritableX    float64
	WritableY    float64
	WritableW    float64
	WritableH    float64
	Ready        bool
}

// MaxGridCoordinate bounds both user-supplied and computed grid indices.
const MaxGridCoordinate = 10000

// RelativePlacement names another grid shape on the same slide.
type RelativePlacement struct {
	Direction string `json:"direction"`
	Target    string `json:"target"`
}

// Node is a placed diagram element.
type Node struct {
	ID           string
	Label        string
	Subtitle     string
	Kind         ShapeKind
	Icon         string // catalog name, e.g. cloud, database
	IconPos      IconPosition
	CodeLang     string // for shape code
	Code         string // source body
	Fill         string
	Stroke       string
	Accent       string // infobox left stripe
	FontSize     float64
	Layer        int
	Row          int
	Column       int
	AtSet        bool               // numbered slot or resolved relative chain (column zero is valid)
	Relative     *RelativePlacement `json:"-"`
	Fixed        bool
	DX           float64 // explicit post-layout horizontal nudge
	DY           float64 // explicit post-layout vertical nudge
	AllowOverlap bool    // intentional overlap; source order controls order within the plane
	Parent       string
	MinW         float64 // explicit w= minimum from the spec
	MinH         float64 // explicit h= minimum from the spec
	Rect         Rect
	Interior     InteriorLayout
}

// Edge connects two nodes with optional anchor sides and label.
type Edge struct {
	From, To         string
	Label            string
	FromSide, ToSide Side
	Dashed           bool
	Color            string
	LabelLayout      *EdgeLabelLayout `json:"-"` // resolved only on routed edges
}

// RoutedEdge is a laid-out connector.
type RoutedEdge struct {
	// Edge carries resolved sides. Keep which ones the router was free to choose.
	AutoFrom, AutoTo bool `json:"-"`
	Edge             Edge
	Key              string
	Points           [][]float64
}

// Diagram is the fully resolved scene.
type Diagram struct {
	Title       string
	Subtitle    string
	Layout      LayoutMode
	Style       RenderStyle
	Gap         float64
	Padding     float64
	SlideAspect string // e.g. 16x9 — slide export framing
	Theme       ThemeConfig
	Nodes       []Node
	Edges       []Edge
	Routed      []RoutedEdge
	EdgePaths   map[string][][]float64 // legacy access by key
}

// DefaultSlideAspect is used for decks without an explicit slide size.
const DefaultSlideAspect = "16x9"

// SlideSpec is one declarative slide (PowerPoint-like deck from KDL).
type SlideSpec struct {
	Title string
	Nodes []NodeSpec
	Edges []EdgeSpec
}

// Deck is a multi-slide document after layout.
type Deck struct {
	Title       string
	Subtitle    string
	SlideAspect string
	Theme       ThemeConfig
	Slides      []Diagram
}

// Spec is the input document (KDL).
type Spec struct {
	Title       string      `yaml:"title" json:"title"`
	Subtitle    string      `yaml:"subtitle" json:"subtitle"`
	Layout      LayoutMode  `yaml:"layout" json:"layout"`
	Style       RenderStyle `yaml:"style" json:"style"`
	Gap         float64     `yaml:"gap" json:"gap"`
	Padding     float64     `yaml:"padding" json:"padding"`
	SlideAspect string      `yaml:"slideAspect" json:"slideAspect"` // slide=16x9
	Theme       ThemeConfig `yaml:"theme" json:"theme"`
	Slides      []SlideSpec `yaml:"slides" json:"slides"`
	Nodes       []NodeSpec  `yaml:"nodes" json:"nodes"`
	Edges       []EdgeSpec  `yaml:"edges" json:"edges"`
}

type NodeSpec struct {
	ID           string       `yaml:"id" json:"id"`
	Label        string       `yaml:"label" json:"label"`
	Subtitle     string       `yaml:"subtitle" json:"subtitle"`
	Kind         ShapeKind    `yaml:"kind" json:"kind"`
	Icon         string       `yaml:"icon" json:"icon"`
	IconPos      IconPosition `yaml:"iconPos" json:"iconPos,omitempty"`
	Fill         string       `yaml:"fill" json:"fill"`
	Stroke       string       `yaml:"stroke" json:"stroke"`
	Accent       string       `yaml:"accent" json:"accent"`
	FontSize     float64      `yaml:"fontSize" json:"fontSize"`
	Layer        int          `yaml:"layer" json:"layer"`
	Row          int          `yaml:"row" json:"row"`
	AtSet        bool         `yaml:"atSet" json:"atSet,omitempty"`
	Parent       string       `yaml:"parent" json:"parent"`
	W            float64      `yaml:"w" json:"w"`
	H            float64      `yaml:"h" json:"h"`
	X            *float64     `yaml:"x" json:"x"`
	Y            *float64     `yaml:"y" json:"y"`
	DX           float64      `yaml:"dx" json:"dx,omitempty"`
	DY           float64      `yaml:"dy" json:"dy,omitempty"`
	AllowOverlap bool         `yaml:"allowOverlap" json:"allowOverlap,omitempty"`
	CodeLang     string       `yaml:"lang" json:"lang,omitempty"`
	Code         string       `yaml:"source" json:"source,omitempty"`

	Relative *RelativePlacement `yaml:"relative,omitempty" json:"relative,omitempty"`
}

type EdgeSpec struct {
	From     string `yaml:"from" json:"from"`
	To       string `yaml:"to" json:"to"`
	Label    string `yaml:"label" json:"label"`
	FromSide Side   `yaml:"fromSide" json:"fromSide"`
	ToSide   Side   `yaml:"toSide" json:"toSide"`
	Dashed   bool   `yaml:"dashed" json:"dashed"`
	Color    string `yaml:"color" json:"color"`
}

// Collision between nodes.
type Collision struct {
	SlideIndex int     `json:"slide_index,omitempty"` // 1-based deck slide; 0 for standalone geometry
	A          string  `json:"a"`
	B          string  `json:"b"`
	ABounds    Rect    `json:"a_bounds"`
	BBounds    Rect    `json:"b_bounds"`
	Overlap    Rect    `json:"overlap"`
	MoveBX     float64 `json:"move_b_x"`
	MoveBY     float64 `json:"move_b_y"`
}

// EdgeCollision describes a routing problem.
type EdgeCollision struct {
	EdgeKey string
	Kind    string // node_crossing, edge_crossing
	With    string
}
