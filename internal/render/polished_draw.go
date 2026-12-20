package render

import (
	"bytes"
	"math"
	"strconv"
	"strings"

	"github.com/niklas-heer/sceno/internal/fonts"
	"github.com/niklas-heer/sceno/internal/geom"
	"github.com/niklas-heer/sceno/internal/highlight"
	"github.com/niklas-heer/sceno/internal/icons"
	"github.com/niklas-heer/sceno/internal/measure"
	"github.com/niklas-heer/sceno/internal/model"
	"github.com/niklas-heer/sceno/internal/theme"

	"github.com/fogleman/gg"
	gofpdf "github.com/go-pdf/fpdf"
)

const polishedIconSize = measure.IconSize

// pdfSemiBold keys the semibold face. fpdf reads the letters S and U in a style
// string as strikeout and underline, so "SB" struck through every such label.
const pdfSemiBold = "D"

// DrawPolishedGG renders the polished scene (fallback when SVG raster fails).
func DrawPolishedGG(dc *gg.Context, d model.Diagram, ox, oy, scale float64, vp Viewport) {
	useDiagramPalette(d)
	w := vp.Width * scale
	h := vp.Height * scale
	if paint.BgCanvas == "none" {
		dc.SetRGBA(0, 0, 0, 0)
	} else {
		setGGColor(dc, paint.BgCanvas)
	}
	dc.DrawRoundedRectangle(ox, oy, w, h, 12*scale)
	dc.Fill()

	if d.Title != "" {
		tx, ty := vp.PX(vp.MinX+theme.CanvasTextInset, vp.MinY+theme.HeaderTitleBaseline, scale)
		setGGFont(dc, fonts.WeightBold, theme.TitleSize*scale)
		setGGColor(dc, paint.FgPrimary)
		dc.DrawString(d.Title, tx+ox, ty+oy)
	}
	if d.Subtitle != "" {
		tx, ty := vp.PX(vp.MinX+theme.CanvasTextInset, vp.MinY+theme.HeaderSubtitleBaseline, scale)
		setGGFont(dc, fonts.WeightRegular, theme.SubtitleSize*scale)
		setGGColor(dc, paint.FgMuted)
		dc.DrawString(d.Subtitle, tx+ox, ty+oy)
	}

	for _, n := range nodesBeforeEdges(&d) {
		drawPolishedNodeGG(dc, n, vp, ox, oy, scale)
	}
	for _, re := range d.Routed {
		lctx := LabelContext(d, re.Edge)
		drawPolishedEdgeGG(dc, re.Points, re.Edge, lctx, vp, ox, oy, scale)
	}
	for _, n := range nodesAfterEdges(&d) {
		drawPolishedNodeGG(dc, n, vp, ox, oy, scale)
	}
	for _, re := range d.Routed {
		if strings.TrimSpace(re.Edge.Label) == "" {
			continue
		}
		lctx := LabelContext(d, re.Edge)
		drawEdgeLabelGG(dc, re.Points, re.Edge, lctx, vp, ox, oy, scale)
	}
	for _, re := range d.Routed {
		drawArrowHeadGG(dc, re.Points, re.Edge, vp, ox, oy, scale)
	}
}

// DrawPolishedPDF renders the polished scene to gofpdf (PDF export).
func DrawPolishedPDF(pdf *gofpdf.Fpdf, d model.Diagram, minX, minY float64) {
	useDiagramPalette(d)
	registerPDFFonts(pdf)
	w, h := pdf.GetPageSize()
	setPDFFillColor(pdf, paint.BgCanvas)
	pdf.Rect(0, 0, w, h, "F")
	drawPolishedPDFContent(pdf, d, minX, minY)
}

// DrawPolishedPDFSlide renders d on a page the size of frame, with the scene
// scaled and centered exactly as PolishedSVGSlide places it, so slide PDF
// pages match slide SVG, PNG, and HTML decks.
func DrawPolishedPDFSlide(pdf *gofpdf.Fpdf, d model.Diagram, frame SlideFrame) {
	useDiagramPalette(d)
	registerPDFFonts(pdf)
	setPDFFillColor(pdf, paint.BgCanvas)
	pdf.Rect(0, 0, frame.Width, frame.Height, "F")
	vp := frame.Content
	// Content is drawn relative to the viewport origin; fold that origin into
	// the slide translation (slide = world*scale + offset).
	pdf.TransformBegin()
	pdf.TransformTranslate(frame.OffsetX+vp.MinX*frame.Scale, frame.OffsetY+vp.MinY*frame.Scale)
	pdf.TransformScale(frame.Scale*100, frame.Scale*100, 0, 0)
	drawPolishedPDFContent(pdf, d, vp.MinX, vp.MinY)
	pdf.TransformEnd()
}

// SlideFrameOf returns the slide frame PolishedSVGSlide uses for d.
func SlideFrameOf(d model.Diagram) SlideFrame {
	aspect := d.SlideAspect
	if aspect == "" {
		aspect = Aspect16x9
	}
	return SlideFrameFrom(d, aspect)
}

func drawPolishedPDFContent(pdf *gofpdf.Fpdf, d model.Diagram, minX, minY float64) {
	if d.Title != "" {
		setPDFFont(pdf, "B", theme.TitleSize)
		setPDFTextColor(pdf, paint.FgPrimary)
		pdf.Text(theme.CanvasTextInset, theme.HeaderTitleBaseline, pdfText(d.Title))
	}
	if d.Subtitle != "" {
		setPDFFont(pdf, "", theme.SubtitleSize)
		setPDFTextColor(pdf, paint.FgMuted)
		pdf.Text(theme.CanvasTextInset, theme.HeaderSubtitleBaseline, pdfText(d.Subtitle))
	}

	for _, n := range nodesBeforeEdges(&d) {
		drawPolishedNodePDF(pdf, n, minX, minY)
	}
	for _, re := range d.Routed {
		lctx := LabelContext(d, re.Edge)
		drawPolishedEdgePDF(pdf, re.Points, re.Edge, lctx, minX, minY)
	}
	for _, n := range nodesAfterEdges(&d) {
		drawPolishedNodePDF(pdf, n, minX, minY)
	}
	for _, re := range d.Routed {
		if strings.TrimSpace(re.Edge.Label) == "" {
			continue
		}
		lctx := LabelContext(d, re.Edge)
		drawEdgeLabelPDF(pdf, re.Points, re.Edge, lctx, minX, minY)
	}
	for _, re := range d.Routed {
		drawArrowHeadPDF(pdf, re.Points, re.Edge, minX, minY)
	}
}

func drawPolishedNodeGG(dc *gg.Context, n model.Node, vp Viewport, ox, oy, scale float64) {
	x, y := vp.PX(n.Rect.X, n.Rect.Y, scale)
	x += ox
	y += oy
	w := n.Rect.W * scale
	h := n.Rect.H * scale
	fill := n.Fill
	if fill == "" {
		fill = paint.BgCard
	}
	stroke := n.Stroke
	if stroke == "" {
		stroke = paint.Border
	}
	fr, fg, fb := hexRGB(fill, 1, 1, 1)
	sr, sg, sb := hexRGB(stroke, 0.88, 0.9, 0.93)
	dc.SetRGB(fr, fg, fb)
	dc.SetLineWidth(1.5 * scale)

	switch model.NormalizeShape(n.Kind) {
	case model.ShapeActor:
		if n.Icon != "" {
			dc.DrawRoundedRectangle(x, y, w, h, 14*scale)
			dc.FillPreserve()
			dc.SetRGB(sr, sg, sb)
			dc.Stroke()
		} else {
			drawActorGG(dc, n, x, y, w, h, scale, sr, sg, sb)
		}
	case model.ShapeEllipse, model.ShapeCircle:
		dc.DrawEllipse(x+w/2, y+h/2, w/2, h/2)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeDiamond:
		cx, cy := x+w/2, y+h/2
		drawPolygonGG(dc, [][2]float64{{cx, y}, {x + w, cy}, {cx, y + h}, {x, cy}}, sr, sg, sb)
	case model.ShapeHexagon:
		drawRegularPolygonGG(dc, x+w/2, y+h/2, w/2, h/2, 6, math.Pi/6, sr, sg, sb)
	case model.ShapeOctagon:
		drawRegularPolygonGG(dc, x+w/2, y+h/2, w/2, h/2, 8, math.Pi/8, sr, sg, sb)
	case model.ShapeTriangle:
		drawPolygonGG(dc, [][2]float64{{x + w/2, y}, {x + w, y + h}, {x, y + h}}, sr, sg, sb)
	case model.ShapeParallelogram:
		skew := w * 0.15
		drawPolygonGG(dc, [][2]float64{{x + skew, y}, {x + w, y}, {x + w - skew, y + h}, {x, y + h}}, sr, sg, sb)
	case model.ShapeCylinder:
		ry := CylinderRimRY(w/scale, h/scale) * scale
		cx := x + w/2
		// Body with bottom bulge; the top seam stays unstroked (rim closes it).
		dc.MoveTo(x, y+ry)
		dc.LineTo(x, y+h-ry)
		dc.DrawEllipticalArc(cx, y+h-ry, w/2, ry, math.Pi, 0)
		dc.LineTo(x+w, y+ry)
		dc.ClosePath()
		dc.Fill()
		dc.MoveTo(x, y+ry)
		dc.LineTo(x, y+h-ry)
		dc.DrawEllipticalArc(cx, y+h-ry, w/2, ry, math.Pi, 0)
		dc.LineTo(x+w, y+ry)
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
		dc.SetRGB(fr, fg, fb)
		dc.DrawEllipse(cx, y+ry, w/2, ry)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeCloud:
		start, curves := cloudPath(model.Rect{X: x, Y: y, W: w, H: h})
		dc.MoveTo(start[0], start[1])
		for _, c := range curves {
			dc.CubicTo(c[0], c[1], c[2], c[3], c[4], c[5])
		}
		dc.ClosePath()
		dc.SetRGB(fr, fg, fb)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeDocument:
		fold := math.Min(w*0.22, 22*scale)
		drawPolygonGG(dc, [][2]float64{{x, y}, {x + w - fold, y}, {x + w, y + fold}, {x + w, y + h}, {x, y + h}}, sr, sg, sb)
		dc.MoveTo(x+w-fold, y)
		dc.LineTo(x+w-fold, y+fold)
		dc.LineTo(x+w, y+fold)
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapePill:
		dc.DrawRoundedRectangle(x, y, w, h, h/2)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeTextbox:
		dc.DrawRoundedRectangle(x, y, w, h, 6*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeInfobox:
		dc.DrawRoundedRectangle(x, y, w, h, 10*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
		accent := n.Accent
		if accent == "" {
			accent = theme.Accent
		}
		ar, ag, ab := hexRGB(accent, 0.49, 0.23, 0.93)
		dc.SetRGB(ar, ag, ab)
		dc.DrawRectangle(x, y, 4*scale, h)
		dc.Fill()
	case model.ShapeNote:
		dc.DrawRoundedRectangle(x, y, w, h, 4*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
		fold := math.Min(18*scale, math.Min(w, h)*0.28)
		dc.MoveTo(x+w-fold, y+h)
		dc.LineTo(x+w, y+h-fold)
		dc.LineTo(x+w, y+h)
		dc.ClosePath()
		dc.SetRGB(fr, fg, fb)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	case model.ShapeLane:
		lr, lg, lb := hexRGB(paint.BgLane, 0.97, 0.98, 0.99)
		dc.SetRGB(lr, lg, lb)
		dc.SetDash(6*scale, 4*scale)
		dc.DrawRoundedRectangle(x, y, w, h, 12*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
		dc.SetDash()
	case model.ShapeFrame, model.ShapeGroup:
		lr, lg, lb := hexRGB(paint.BgLane, 0.97, 0.98, 0.99)
		dc.SetRGB(lr, lg, lb)
		dc.DrawRoundedRectangle(x, y, w, h, 14*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	default:
		dc.DrawRoundedRectangle(x, y, w, h, 12*scale)
		dc.FillPreserve()
		dc.SetRGB(sr, sg, sb)
		dc.Stroke()
	}

	if model.IsContainer(n.Kind) {
		if n.Label != "" {
			setGGFont(dc, fonts.WeightSemiBold, theme.LaneLabelSize*scale)
			setGGColor(dc, paint.FgMuted)
			dc.DrawString(n.Label, x+14*scale, y+14*scale)
		}
		return
	}
	if n.Icon != "" {
		ix, iy := IconRect(n, polishedIconSize)
		px, py := vp.PX(ix, iy, scale)
		icons.Draw(dc, n.Icon, px+ox, py+oy, polishedIconSize*scale, paint.FgSecondary)
	}
	drawPolishedLabelGG(dc, n, x, y, w, h, scale)
}

func drawPolygonGG(dc *gg.Context, points [][2]float64, sr, sg, sb float64) {
	for i, point := range points {
		if i == 0 {
			dc.MoveTo(point[0], point[1])
		} else {
			dc.LineTo(point[0], point[1])
		}
	}
	dc.ClosePath()
	dc.FillPreserve()
	dc.SetRGB(sr, sg, sb)
	dc.Stroke()
}

func drawRegularPolygonGG(dc *gg.Context, cx, cy, rx, ry float64, sides int, offset, sr, sg, sb float64) {
	points := make([][2]float64, sides)
	for i := range points {
		angle := offset + float64(i)*2*math.Pi/float64(sides)
		points[i] = [2]float64{cx + rx*math.Cos(angle), cy + ry*math.Sin(angle)}
	}
	drawPolygonGG(dc, points, sr, sg, sb)
}

func drawPolishedLabelGG(dc *gg.Context, n model.Node, x, y, w, h, scale float64) {
	if n.Label == "" && n.Subtitle == "" {
		return
	}
	cl := measure.LayoutFor(n)
	fs := cl.FontSize
	if fs <= 0 {
		fs = theme.NodeSize
	}
	setGGFont(dc, fonts.WeightMedium, fs*scale)
	setGGColor(dc, paint.FgPrimary)
	lines := strings.Split(n.Label, "\n")
	lh := cl.TitleLineH * scale
	for i, line := range lines {
		tw, _ := dc.MeasureString(line)
		tx := x + cl.WritableX*scale + (cl.WritableW*scale-tw)/2
		if cl.InlineIcon {
			tx = x + cl.TitleX*scale
		}
		dc.DrawString(line, tx, y+cl.TitleStartY*scale+float64(i)*lh)
	}
	if cl.HasSubtitle {
		subSize := cl.SubtitleSize
		if subSize <= 0 {
			subSize = theme.SubSize
		}
		setGGFont(dc, fonts.WeightRegular, subSize*scale)
		setGGColor(dc, paint.FgMuted)
		sw, _ := dc.MeasureString(n.Subtitle)
		sx := x + cl.WritableX*scale + (cl.WritableW*scale-sw)/2
		if cl.InlineIcon {
			sx = x + cl.TitleX*scale
		}
		dc.DrawString(n.Subtitle, sx, y+cl.SubtitleY*scale)
	}
}

func drawPolishedEdgeGG(dc *gg.Context, pts [][]float64, e model.Edge, lctx *geom.EdgeLabelContext, vp Viewport, ox, oy, scale float64) {
	segments := edgePathSegments(pts, e, lctx)
	if len(segments) == 0 {
		return
	}
	stroke := e.Color
	if stroke == "" {
		stroke = paint.EdgeDefault
	}
	r, g, b := hexRGB(stroke, 0.39, 0.45, 0.55)
	dc.SetRGB(r, g, b)
	dc.SetLineWidth(theme.EdgeWidth * scale)
	dc.SetLineCap(gg.LineCapRound)
	dc.SetLineJoin(gg.LineJoinRound)
	if e.Dashed {
		dc.SetDash(5*scale, 4*scale)
	}
	gpts := geom.SimplifyPath(segments[0])
	gpts = geom.TrimArrowEnd(gpts)
	for i := 1; i < len(gpts); i++ {
		x1, y1 := vp.PX(gpts[i-1].X, gpts[i-1].Y, scale)
		x2, y2 := vp.PX(gpts[i].X, gpts[i].Y, scale)
		dc.DrawLine(x1+ox, y1+oy, x2+ox, y2+oy)
	}
	dc.Stroke()
	dc.SetDash()
}

func drawArrowHeadGG(dc *gg.Context, pts [][]float64, e model.Edge, vp Viewport, ox, oy, scale float64) {
	gpts := geom.SimplifyPath(geom.SlicesToPath(pts))
	ag, ok := geom.ArrowGeometryForPath(gpts)
	if !ok {
		return
	}
	stroke := e.Color
	if stroke == "" {
		stroke = paint.FgMuted
	}
	t1, t2, t3 := geom.ArrowHeadPoints(ag.Prev, ag.Tip, theme.ArrowMarkerSize)
	for i, p := range []geom.Point{t1, t2, t3} {
		x, y := vp.PX(p.X, p.Y, scale)
		if i == 0 {
			dc.MoveTo(x+ox, y+oy)
		} else {
			dc.LineTo(x+ox, y+oy)
		}
	}
	dc.ClosePath()
	setGGColor(dc, stroke)
	dc.Fill()
}

func drawPolishedNodePDF(pdf *gofpdf.Fpdf, n model.Node, minX, minY float64) {
	x := n.Rect.X - minX
	y := n.Rect.Y - minY
	w := n.Rect.W
	h := n.Rect.H
	kind := model.NormalizeShape(n.Kind)
	if kind == model.ShapeCode {
		drawCodeBlockPDF(pdf, n, x, y, w, h)
		return
	}
	paintPDFShape(pdf, pdfNodeStyleFor(n), func(op string) {
		drawNodeShapePDF(pdf, n, kind, x, y, w, h, op)
	})

	if model.IsContainer(n.Kind) {
		if n.Label != "" {
			setPDFFont(pdf, pdfSemiBold, theme.LaneLabelSize)
			setPDFTextColor(pdf, paint.FgMuted)
			pdf.Text(x+14, y+14, pdfText(n.Label))
		}
		return
	}
	if n.Icon != "" {
		ix, iy := IconRect(n, polishedIconSize)
		data, err := icons.PNG(n.Icon, 64, paint.FgSecondary)
		if err == nil {
			key := "sceno-icon-" + n.Icon + "-" + strings.TrimPrefix(paint.FgSecondary, "#")
			opt := gofpdf.ImageOptions{ImageType: "PNG", ReadDpi: true}
			pdf.RegisterImageOptionsReader(key, opt, bytes.NewReader(data))
			pdf.ImageOptions(key, ix-minX, iy-minY, polishedIconSize, polishedIconSize, false, opt, 0, "")
		}
	}
	drawPolishedLabelPDF(pdf, n, x, y, w, h)
}

func regularPolygonPDF(cx, cy, rx, ry float64, sides int, offset float64) []gofpdf.PointType {
	points := make([]gofpdf.PointType, sides)
	for i := range points {
		angle := offset + float64(i)*2*math.Pi/float64(sides)
		points[i] = gofpdf.PointType{X: cx + rx*math.Cos(angle), Y: cy + ry*math.Sin(angle)}
	}
	return points
}

// pdfPaint is a resolved PDF color; a is its alpha, and 0 paints nothing.
type pdfPaint struct {
	r, g, b int
	a       float64
}

// resolvePDFPaint resolves any CSS color SVG accepts, using fallback when the
// value cannot be resolved. Standalone SVG inherits black by default.
func resolvePDFPaint(color, fallback string) pdfPaint {
	if strings.EqualFold(strings.TrimSpace(color), "currentcolor") {
		return pdfPaint{a: 1}
	}
	c, ok := theme.ParseColor(color)
	if !ok {
		c, ok = theme.ParseColor(fallback)
	}
	if !ok {
		return pdfPaint{}
	}
	return pdfPaint{r: int(c.R), g: int(c.G), b: int(c.B), a: c.A}
}

// pdfShapeStyle carries the paint attributes shapeSVG gives a shape.
type pdfShapeStyle struct {
	fill, stroke   pdfPaint
	width, opacity float64
	dash           []float64
}

func pdfNodeStyleFor(n model.Node) pdfShapeStyle {
	fill := n.Fill
	if fill == "" {
		fill = defaultFill(n.Kind)
	}
	stroke := n.Stroke
	if stroke == "" {
		stroke = paint.Border
	}
	s := pdfShapeStyle{width: 1.5, opacity: 1}
	switch model.NormalizeShape(n.Kind) {
	case model.ShapeTextbox, model.ShapeNote, model.ShapeInfobox:
		s.width = 1
	case model.ShapeLane:
		fill, s.width, s.opacity, s.dash = paint.BgLane, 1, 0.95, []float64{6, 4}
	case model.ShapeFrame:
		fill, s.opacity = paint.BgLane, 0.92
	}
	s.fill = resolvePDFPaint(fill, paint.BgCard)
	s.stroke = resolvePDFPaint(stroke, paint.Border)
	return s
}

// paintPDFShape calls draw with an fpdf style string. Fill and stroke share one
// pass when their alpha matches; otherwise each gets its own pass, because
// fpdf applies a single alpha to both.
func paintPDFShape(pdf *gofpdf.Fpdf, s pdfShapeStyle, draw func(op string)) {
	pdf.SetLineWidth(s.width)
	pdf.SetFillColor(s.fill.r, s.fill.g, s.fill.b)
	pdf.SetDrawColor(s.stroke.r, s.stroke.g, s.stroke.b)
	if s.dash != nil {
		pdf.SetDashPattern(s.dash, 0)
		defer pdf.SetDashPattern(nil, 0)
	}
	fa, sa := s.fill.a*s.opacity, s.stroke.a*s.opacity
	if fa > 0 && fa == sa {
		withPDFAlpha(pdf, fa, func() { draw("FD") })
		return
	}
	if fa > 0 {
		withPDFAlpha(pdf, fa, func() { draw("F") })
	}
	if sa > 0 {
		withPDFAlpha(pdf, sa, func() { draw("D") })
	}
}

func withPDFAlpha(pdf *gofpdf.Fpdf, alpha float64, fn func()) {
	if alpha >= 1 {
		fn()
		return
	}
	pdf.SetAlpha(alpha, "Normal")
	fn()
	pdf.SetAlpha(1, "Normal")
}

// drawNodeShapePDF draws the silhouette shapeSVG draws, with op selecting fill
// ("F"), stroke ("D") or both ("FD").
func drawNodeShapePDF(pdf *gofpdf.Fpdf, n model.Node, kind model.ShapeKind, x, y, w, h float64, op string) {
	fills := strings.Contains(op, "F")
	strokes := strings.Contains(op, "D")
	switch kind {
	case model.ShapeActor:
		if n.Icon != "" {
			pdf.RoundedRect(x, y, w, h, 14, "1234", op)
			return
		}
		g := geom.ActorFigure(model.Rect{X: x, Y: y, W: w, H: h}, n.Label != "" || n.Subtitle != "", 1)
		pdf.Circle(g.CenterX, g.HeadY, g.HeadRadius, op)
		if strokes {
			pdf.SetLineCapStyle("round")
			pdf.Line(g.CenterX, g.ShoulderY, g.CenterX, g.HipY)
			pdf.Line(g.ArmLeft, g.ArmY, g.ArmRight, g.ArmY)
			pdf.Line(g.CenterX, g.HipY, g.LegLeft, g.FootY)
			pdf.Line(g.CenterX, g.HipY, g.LegRight, g.FootY)
			pdf.SetLineCapStyle("butt")
		}
	case model.ShapeEllipse, model.ShapeCircle:
		pdf.Ellipse(x+w/2, y+h/2, w/2, h/2, 0, op)
	case model.ShapeDiamond:
		cx, cy := x+w/2, y+h/2
		pdf.Polygon([]gofpdf.PointType{{X: cx, Y: y}, {X: x + w, Y: cy}, {X: cx, Y: y + h}, {X: x, Y: cy}}, op)
	case model.ShapeHexagon:
		pdf.Polygon(regularPolygonPDF(x+w/2, y+h/2, w/2, h/2, 6, math.Pi/6), op)
	case model.ShapeOctagon:
		pdf.Polygon(regularPolygonPDF(x+w/2, y+h/2, w/2, h/2, 8, math.Pi/8), op)
	case model.ShapeTriangle:
		pdf.Polygon([]gofpdf.PointType{{X: x + w/2, Y: y}, {X: x + w, Y: y + h}, {X: x, Y: y + h}}, op)
	case model.ShapeParallelogram:
		skew := w * 0.15
		pdf.Polygon([]gofpdf.PointType{{X: x + skew, Y: y}, {X: x + w, Y: y}, {X: x + w - skew, Y: y + h}, {X: x, Y: y + h}}, op)
	case model.ShapeCylinder:
		ry := CylinderRimRY(w, h)
		// Fill the body without seams; stroke only the sides and bottom bulge
		// so no line crosses the interior (parity with SVG).
		if fills {
			pdf.Rect(x, y+ry, w, h-2*ry, "F")
			pdf.Arc(x+w/2, y+h-ry, w/2, ry, 0, 180, 360, "F")
		}
		if strokes {
			pdf.Arc(x+w/2, y+h-ry, w/2, ry, 0, 180, 360, "D")
			pdf.Line(x, y+ry, x, y+h-ry)
			pdf.Line(x+w, y+ry, x+w, y+h-ry)
		}
		pdf.Ellipse(x+w/2, y+ry, w/2, ry, 0, op)
	case model.ShapeCloud:
		start, curves := cloudPath(model.Rect{X: x, Y: y, W: w, H: h})
		pdf.MoveTo(start[0], start[1])
		for _, c := range curves {
			pdf.CurveBezierCubicTo(c[0], c[1], c[2], c[3], c[4], c[5])
		}
		pdf.ClosePath()
		pdf.DrawPath(op)
	case model.ShapeDocument:
		fold := math.Min(w*0.22, 22)
		pdf.Polygon([]gofpdf.PointType{{X: x, Y: y}, {X: x + w - fold, Y: y}, {X: x + w, Y: y + fold}, {X: x + w, Y: y + h}, {X: x, Y: y + h}}, op)
		corner := []gofpdf.PointType{{X: x + w - fold, Y: y}, {X: x + w, Y: y + fold}, {X: x + w - fold, Y: y + fold}}
		if fills {
			c := resolvePDFPaint(paint.BgTextbox, theme.BgTextbox)
			pdf.SetFillColor(c.r, c.g, c.b)
			pdf.Polygon(corner, "F")
			f := pdfNodeStyleFor(n).fill
			pdf.SetFillColor(f.r, f.g, f.b)
		}
		if strokes {
			pdf.Polygon(corner, "D")
		}
	case model.ShapePill:
		pdf.RoundedRect(x, y, w, h, h/2, "1234", op)
	case model.ShapeTextbox:
		pdf.RoundedRect(x, y, w, h, 6, "1234", op)
	case model.ShapeInfobox:
		pdf.RoundedRect(x, y, w, h, 10, "1234", op)
		if fills {
			accent := n.Accent
			if accent == "" {
				accent = paint.AccentBrand
			}
			a := resolvePDFPaint(accent, theme.AccentBrand)
			pdf.SetFillColor(a.r, a.g, a.b)
			pdf.RoundedRect(x, y, 4, h, 2, "1234", "F")
			f := pdfNodeStyleFor(n).fill
			pdf.SetFillColor(f.r, f.g, f.b)
		}
	case model.ShapeNote:
		pdf.RoundedRect(x, y, w, h, 4, "1234", op)
		if fills {
			pdf.Polygon([]gofpdf.PointType{{X: x + w - 18, Y: y + h}, {X: x + w, Y: y + h - 18}, {X: x + w, Y: y + h}}, "F")
		}
	case model.ShapeLane:
		pdf.RoundedRect(x, y, w, h, theme.RadiusLane, "1234", op)
	case model.ShapeFrame:
		pdf.RoundedRect(x, y, w, h, 14, "1234", op)
	default:
		pdf.RoundedRect(x, y, w, h, theme.RadiusCard, "1234", op)
	}
}

func drawPolishedLabelPDF(pdf *gofpdf.Fpdf, n model.Node, x, y, w, h float64) {
	if n.Label == "" && n.Subtitle == "" {
		return
	}
	cl := measure.LayoutFor(n)
	fs := cl.FontSize
	if fs <= 0 {
		fs = theme.NodeSize
	}
	setPDFFont(pdf, "M", fs)
	setPDFTextColor(pdf, paint.FgPrimary)
	lines := strings.Split(pdfText(n.Label), "\n")
	lineH := cl.TitleLineH
	for i, line := range lines {
		tw := pdf.GetStringWidth(line)
		tx := x + cl.WritableX + (cl.WritableW-tw)/2
		if cl.InlineIcon {
			tx = x + cl.TitleX
		}
		pdf.Text(tx, y+cl.TitleStartY+float64(i)*lineH, line)
	}
	if cl.HasSubtitle {
		subSize := cl.SubtitleSize
		if subSize <= 0 {
			subSize = theme.SubSize
		}
		setPDFFont(pdf, "", subSize)
		setPDFTextColor(pdf, paint.FgMuted)
		subtitle := pdfText(n.Subtitle)
		tw := pdf.GetStringWidth(subtitle)
		tx := x + cl.WritableX + (cl.WritableW-tw)/2
		if cl.InlineIcon {
			tx = x + cl.TitleX
		}
		pdf.Text(tx, y+cl.SubtitleY, subtitle)
	}
}

func drawCodeBlockPDF(pdf *gofpdf.Fpdf, n model.Node, x, y, w, h float64) {
	fill := n.Fill
	if fill == "" {
		fill = paint.BgCode
	}
	stroke := n.Stroke
	if stroke == "" {
		stroke = paint.Border
	}
	paintPDFShape(pdf, pdfShapeStyle{
		fill:    resolvePDFPaint(fill, paint.BgCode),
		stroke:  resolvePDFPaint(stroke, paint.Border),
		width:   1,
		opacity: 1,
	}, func(op string) { pdf.RoundedRect(x, y, w, h, 8, "1234", op) })

	body := n.Code
	if body == "" {
		body = n.Label
	}
	lang := n.CodeLang
	if lang == "" {
		lang = "text"
	}
	lineY := y + codePadY + codeFontSize
	if n.Label != "" && n.Label != body {
		setPDFFont(pdf, pdfSemiBold, codeFontSize)
		setPDFTextColor(pdf, paint.FgMuted)
		pdf.Text(x+codePadX, y+14, pdfText(n.Label))
		lineY += 18
	}
	setPDFFont(pdf, "", codeFontSize)
	for _, line := range strings.Split(body, "\n") {
		line = expandCodeTabs(pdfText(line))
		lineX := x + codePadX
		for _, span := range highlight.Tokenize(lang, line) {
			setPDFTextColor(pdf, codeColor(span.Kind))
			pdf.Text(lineX, lineY, span.Text)
			lineX += codeSpanWidth(span.Text)
		}
		lineY += codeLineH
		if lineY > y+h-codePadY {
			break
		}
	}
}

func drawPolishedEdgePDF(pdf *gofpdf.Fpdf, pts [][]float64, e model.Edge, lctx *geom.EdgeLabelContext, minX, minY float64) {
	segments := edgePathSegments(pts, e, lctx)
	if len(segments) == 0 {
		return
	}
	stroke := e.Color
	if stroke == "" {
		stroke = paint.EdgeDefault
	}
	c := resolvePDFPaint(stroke, theme.EdgeDefault)
	pdf.SetDrawColor(c.r, c.g, c.b)
	// Match polishedStrokeSegment: width, opacity, round joins and caps,
	// dash rhythm, and the same rounded corner geometry.
	pdf.SetLineWidth(theme.EdgeWidth)
	pdf.SetLineCapStyle("round")
	pdf.SetLineJoinStyle("round")
	alpha := c.a
	if opacity, err := strconv.ParseFloat(paint.EdgeOpacity, 64); err == nil {
		alpha *= opacity
	}
	if alpha <= 0 {
		return
	}
	if alpha < 1 {
		pdf.SetAlpha(alpha, "Normal")
	}
	if e.Dashed {
		pdf.SetDashPattern([]float64{5, 4}, 0)
	} else {
		pdf.SetDashPattern(nil, 0)
	}
	for _, seg := range segments {
		gpts := geom.TrimArrowEnd(geom.SimplifyPath(seg))
		if len(gpts) < 2 {
			continue
		}
		pdfPathFromD(pdf, geom.RoundedPathD(gpts, theme.EdgeCorner), minX, minY)
		pdf.DrawPath("D")
	}
	pdf.SetDashPattern(nil, 0)
	pdf.SetAlpha(1, "Normal")
	pdf.SetLineCapStyle("butt")
	pdf.SetLineJoinStyle("miter")
}

// pdfPathFromD replays the M/L/Q path data produced by geom.RoundedPathD, so
// PDF connectors use exactly the SVG connector geometry.
func pdfPathFromD(pdf *gofpdf.Fpdf, d string, minX, minY float64) {
	fields := strings.Fields(d)
	num := func(i int) float64 {
		v, _ := strconv.ParseFloat(fields[i], 64)
		return v
	}
	var x0, y0 float64
	for i := 0; i < len(fields); {
		switch fields[i] {
		case "M", "L":
			if i+2 >= len(fields) {
				return
			}
			x, y := num(i+1)-minX, num(i+2)-minY
			if fields[i] == "M" {
				pdf.MoveTo(x, y)
			} else {
				pdf.LineTo(x, y)
			}
			x0, y0 = x, y
			i += 3
		case "Q":
			if i+4 >= len(fields) {
				return
			}
			// fpdf's CurveTo emits the PDF "v" operator, which is not a
			// quadratic Bézier. Elevate the quadratic to its exact cubic.
			qx, qy := num(i+1)-minX, num(i+2)-minY
			x, y := num(i+3)-minX, num(i+4)-minY
			pdf.CurveBezierCubicTo(x0+2*(qx-x0)/3, y0+2*(qy-y0)/3, x+2*(qx-x)/3, y+2*(qy-y)/3, x, y)
			x0, y0 = x, y
			i += 5
		default:
			return
		}
	}
}

func drawArrowHeadPDF(pdf *gofpdf.Fpdf, pts [][]float64, e model.Edge, minX, minY float64) {
	gpts := geom.SimplifyPath(geom.SlicesToPath(pts))
	ag, ok := geom.ArrowGeometryForPath(gpts)
	if !ok {
		return
	}
	stroke := e.Color
	if stroke == "" {
		stroke = paint.FgMuted
	}
	c := resolvePDFPaint(stroke, theme.FgMuted)
	pdf.SetFillColor(c.r, c.g, c.b)
	t1, t2, t3 := geom.ArrowHeadPoints(ag.Prev, ag.Tip, theme.ArrowMarkerSize)
	withPDFAlpha(pdf, c.a, func() {
		pdf.Polygon([]gofpdf.PointType{
			{X: t1.X - minX, Y: t1.Y - minY},
			{X: t2.X - minX, Y: t2.Y - minY},
			{X: t3.X - minX, Y: t3.Y - minY},
		}, "F")
	})
}

func drawEdgeLabelGG(dc *gg.Context, pts [][]float64, e model.Edge, lctx *geom.EdgeLabelContext, vp Viewport, ox, oy, scale float64) {
	gpts := geom.SimplifyPath(geom.SlicesToPath(pts))
	if len(gpts) < 2 {
		return
	}
	layout := geom.LayoutEdgeLabel(gpts, e.Label, lctx)
	if layout.BoxW <= 0 {
		return
	}
	px, py := vp.PX(layout.CenterX, layout.CenterY, scale)
	px += ox
	py += oy
	boxW := layout.BoxW * scale
	boxH := layout.BoxH * scale
	fontSize := layout.FontSize * scale
	lineH := layout.LineH * scale
	setGGColor(dc, paint.BgCard)
	dc.DrawRoundedRectangle(px-boxW/2, py-boxH/2, boxW, boxH, 4*scale)
	dc.FillPreserve()
	setGGColor(dc, paint.Border)
	dc.SetLineWidth(1 * scale)
	dc.Stroke()
	setGGFont(dc, fonts.WeightMedium, fontSize)
	setGGColor(dc, paint.FgMuted)
	for i, line := range layout.Lines {
		lineW, _ := dc.MeasureString(line)
		_, ty := vp.PX(layout.CenterX, layout.TextBaselineY(i), scale)
		dc.DrawString(line, px-lineW/2, ty+oy)
		_ = lineH
	}
}

func drawEdgeLabelPDF(pdf *gofpdf.Fpdf, pts [][]float64, e model.Edge, lctx *geom.EdgeLabelContext, minX, minY float64) {
	gpts := geom.SimplifyPath(geom.SlicesToPath(pts))
	if len(gpts) < 2 {
		return
	}
	layout := geom.LayoutEdgeLabel(gpts, e.Label, lctx)
	if layout.BoxW <= 0 {
		return
	}
	// The same pill EdgeLabelSVG draws behind the text.
	bx, by, bw, bh := layout.LabelRect()
	paintPDFShape(pdf, pdfShapeStyle{
		fill:    resolvePDFPaint(paint.BgCard, theme.BgCard),
		stroke:  resolvePDFPaint(paint.Border, theme.Border),
		width:   1,
		opacity: 1,
	}, func(op string) { pdf.RoundedRect(bx-minX, by-minY, bw, bh, 4, "1234", op) })
	setPDFFont(pdf, "M", layout.FontSize)
	setPDFTextColor(pdf, paint.FgMuted)
	for i, line := range layout.Lines {
		line = pdfText(line)
		tw := pdf.GetStringWidth(line)
		pdf.Text(layout.CenterX-minX-tw/2, layout.TextBaselineY(i)-minY, line)
	}
}

func setPDFFillColor(pdf *gofpdf.Fpdf, color string) {
	if color == "none" || color == "" {
		color = "#ffffff"
	}
	r, g, b := hexRGBInt(color, 255, 255, 255)
	pdf.SetFillColor(r, g, b)
}

func setPDFTextColor(pdf *gofpdf.Fpdf, color string) {
	r, g, b := hexRGBInt(color, 15, 23, 42)
	pdf.SetTextColor(r, g, b)
}

// registerPDFFonts embeds the Inter faces once per document; decks call it
// for every page.
func registerPDFFonts(pdf *gofpdf.Fpdf) {
	family := fonts.Family()
	if pdf.GetFontDesc(family, "B").Ascent != 0 {
		return
	}
	for _, pair := range []struct {
		style string
		data  []byte
	}{
		{"", fonts.RegularBytes()},
		{"M", fonts.MediumBytes()},
		{pdfSemiBold, fonts.SemiBoldBytes()},
		{"B", fonts.BoldBytes()},
	} {
		pdf.AddUTF8FontFromBytes(family, pair.style, pair.data)
	}
}

func setPDFFont(pdf *gofpdf.Fpdf, style string, size float64) {
	pdf.SetFont(fonts.Family(), style, size)
}

// LoadFont sets an embedded Inter face on a gg context.
func LoadFont(dc *gg.Context, w fonts.Weight, size float64) {
	setGGFont(dc, w, size)
}

func setGGFont(dc *gg.Context, w fonts.Weight, size float64) {
	face, err := fonts.Face(w, size)
	if err == nil {
		dc.SetFontFace(face)
	}
}

func setGGColor(dc *gg.Context, hex string) {
	r, g, b := hexRGB(hex, 0, 0, 0)
	dc.SetRGB(r, g, b)
}

func hexRGB(hex string, dr, dg, db float64) (float64, float64, float64) {
	ri, gi, bi := hexRGBInt(hex, int(dr*255), int(dg*255), int(db*255))
	return float64(ri) / 255, float64(gi) / 255, float64(bi) / 255
}

func drawActorGG(dc *gg.Context, n model.Node, x, y, w, h, scale, sr, sg, sb float64) {
	g := geom.ActorFigure(model.Rect{X: x, Y: y, W: w, H: h}, n.Label != "" || n.Subtitle != "", scale)
	dc.SetRGB(sr, sg, sb)
	dc.DrawCircle(g.CenterX, g.HeadY, g.HeadRadius)
	dc.Stroke()
	dc.DrawLine(g.CenterX, g.ShoulderY, g.CenterX, g.HipY)
	dc.Stroke()
	dc.DrawLine(g.ArmLeft, g.ArmY, g.ArmRight, g.ArmY)
	dc.Stroke()
	dc.DrawLine(g.CenterX, g.HipY, g.LegLeft, g.FootY)
	dc.Stroke()
	dc.DrawLine(g.CenterX, g.HipY, g.LegRight, g.FootY)
	dc.Stroke()
}

// hexRGBInt resolves any CSS color ValidColor accepts, ignoring alpha;
// transparent or unresolvable values use the default.
func hexRGBInt(color string, defR, defG, defB int) (int, int, int) {
	c, ok := theme.ParseColor(color)
	if !ok || c.A == 0 {
		return defR, defG, defB
	}
	return int(c.R), int(c.G), int(c.B)
}
