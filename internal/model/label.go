package model

// EdgeLabelObstacle is a node, label or title that a label pill must clear.
type EdgeLabelObstacle struct {
	ID     string
	Kind   string
	Bounds Rect
}

// EdgeLabelLayout is the computed label box used for draw and validate.
type EdgeLabelLayout struct {
	CenterX, CenterY float64
	BoxW, BoxH       float64
	Horizontal       bool
	FontSize         float64
	LineH            float64
	Lines            []string
	BlockedBy        []EdgeLabelObstacle
}

// LabelRect returns axis-aligned bounds for a layout.
func (l EdgeLabelLayout) LabelRect() (x, y, w, h float64) {
	if l.BoxW <= 0 {
		return 0, 0, 0, 0
	}
	return l.CenterX - l.BoxW/2, l.CenterY - l.BoxH/2, l.BoxW, l.BoxH
}

// TextBaselineY returns the SVG/gg baseline for line index i (vertically centered block).
func (l EdgeLabelLayout) TextBaselineY(lineIndex int) float64 {
	if len(l.Lines) == 0 {
		return l.CenterY
	}
	blockH := l.FontSize
	if len(l.Lines) > 1 {
		blockH = l.FontSize*float64(len(l.Lines)) + (l.LineH-l.FontSize)*float64(len(l.Lines)-1)
	}
	top := l.CenterY - blockH/2
	return top + l.FontSize*0.82 + float64(lineIndex)*l.LineH
}
