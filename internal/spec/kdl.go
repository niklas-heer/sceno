package spec

import (
	"errors"
	"fmt"
	"math"
	"strconv"
	"strings"
	"unicode"

	"github.com/niklas-heer/sceno/internal/diag"
	"github.com/niklas-heer/sceno/internal/model"
)

// LoadKDL parses KDL bytes into a Spec.
func LoadKDL(data []byte) (model.Spec, error) {
	s, err := parseKDL(string(data))
	if err != nil {
		return model.Spec{}, err
	}
	defaults(&s)
	if err := checkColors(s); err != nil {
		return model.Spec{}, err
	}
	return s, nil
}

type kdlBlock struct {
	lines      []string
	isSlide    bool
	slideTitle string
	// implicit holds bare statements outside any braces (a fragment).
	implicit bool
}

func parseKDL(src string) (model.Spec, error) {
	var s model.Spec
	var stack []kdlBlock
	lines := splitKDLLines(src)

	applyPopped := func(b kdlBlock) error {
		if b.isSlide {
			sl := model.SlideSpec{Title: b.slideTitle}
			if err := applyKDLBlockSlide(&sl, b.lines); err != nil {
				return diag.OnSlide(err, diag.CodeParse, len(s.Slides)+1)
			}
			s.Slides = append(s.Slides, sl)
			return nil
		}
		return applyKDLBlock(&s, b.lines)
	}

	for _, line := range lines {
		line = strings.TrimSpace(line)
		if line == "" {
			continue
		}
		if line == "{" {
			// Brace on its own line (diagram header above it).
			stack = append(stack, kdlBlock{})
			continue
		}
		if line == "}" {
			if len(stack) == 0 || stack[len(stack)-1].implicit {
				return s, fmt.Errorf("unmatched \"}\" with no open block")
			}
			b := stack[len(stack)-1]
			stack = stack[:len(stack)-1]
			if err := applyPopped(b); err != nil {
				return s, err
			}
			continue
		}
		if strings.HasSuffix(line, "{") {
			hdr := strings.TrimSpace(strings.TrimSuffix(line, "{"))
			if strings.HasPrefix(hdr, "slide") {
				title, err := parseSlideHeader(hdr)
				if err != nil {
					return s, err
				}
				stack = append(stack, kdlBlock{isSlide: true, slideTitle: title})
				continue
			}
			if strings.HasPrefix(hdr, "diagram") {
				if err := applyKDLLine(&s, hdr); err != nil {
					return s, err
				}
			} else if hdr != "" {
				// A shape or edge header would otherwise vanish with its block.
				return s, fmt.Errorf("unsupported block %q: only diagram and slide take { }; declare children with parent=ID", hdr+" {")
			}
			stack = append(stack, kdlBlock{})
			continue
		}
		if len(stack) == 0 {
			stack = append(stack, kdlBlock{implicit: true})
		}
		stack[len(stack)-1].lines = append(stack[len(stack)-1].lines, line)
	}
	for len(stack) > 0 {
		b := stack[len(stack)-1]
		if !b.implicit {
			return s, fmt.Errorf("unclosed block: add the missing \"}\"")
		}
		stack = stack[:len(stack)-1]
		if err := applyPopped(b); err != nil {
			return s, err
		}
	}
	return s, nil
}

func parseSlideHeader(hdr string) (string, error) {
	toks, err := tokenizeKDLine(hdr)
	if err != nil || len(toks) < 1 || toks[0].str != "slide" {
		return "", fmt.Errorf("invalid slide header %q", hdr)
	}
	for i := 1; i < len(toks); i++ {
		if toks[i].typ == kdString {
			return toks[i].str, nil
		}
		if toks[i].typ == kdProp && toks[i].key == "title" {
			return toks[i].str, nil
		}
	}
	return "Slide", nil
}

func applyKDLBlockSlide(sl *model.SlideSpec, lines []string) error {
	for _, line := range lines {
		var frag model.Spec
		if err := applyKDLLine(&frag, line); err != nil {
			return err
		}
		sl.Nodes = append(sl.Nodes, frag.Nodes...)
		sl.Edges = append(sl.Edges, frag.Edges...)
	}
	return nil
}

func splitKDLLines(src string) []string {
	var lines []string
	for _, raw := range strings.Split(src, "\n") {
		// Comment markers inside strings belong to their value (URLs and
		// source code commonly contain //). Escaped quotes do not end it.
		quoted := false
		for i := 0; i < len(raw); i++ {
			if quoted && raw[i] == '\\' {
				i++
				continue
			}
			if raw[i] == '"' {
				quoted = !quoted
			} else if !quoted && raw[i] == '/' && i+1 < len(raw) && raw[i+1] == '/' {
				raw = raw[:i]
				break
			}
		}
		lines = append(lines, strings.TrimSpace(raw))
	}
	return lines
}

func applyKDLBlock(s *model.Spec, lines []string) error {
	for _, line := range lines {
		if err := applyKDLLine(s, line); err != nil {
			return err
		}
	}
	return nil
}

func applyKDLLine(s *model.Spec, line string) error {
	toks, err := tokenizeKDLine(line)
	if err != nil {
		return err
	}
	if len(toks) == 0 {
		return nil
	}
	// diagram title="..." layout=auto { ... }  — header line on open block
	if len(toks) >= 1 && toks[0].typ == kdWord && toks[0].str == "diagram" {
		for _, tok := range toks[1:] {
			if tok.typ != kdProp {
				return fmt.Errorf("diagram: unexpected %s; use key=value properties such as title=\"My Diagram\"", tokText(tok))
			}
			if err := applyKDLProp(s, tok); err != nil {
				return err
			}
		}
		return nil
	}

	for i := 0; i < len(toks); {
		if toks[i].typ == kdProp {
			if err := applyKDLProp(s, toks[i]); err != nil {
				return err
			}
			i++
			continue
		}
		if toks[i].typ != kdWord {
			return fmt.Errorf("unexpected %s at start of statement; use shape, edge, title, layout, gap, or padding", tokText(toks[i]))
		}
		kw := toks[i].str
		i++
		switch kw {
		case "title":
			if i < len(toks) {
				s.Title = kdlTokStr(toks[i])
				i++
			}
		case "subtitle":
			if i < len(toks) {
				s.Subtitle = kdlTokStr(toks[i])
				i++
			}
		case "layout", "style", "gap", "padding", "theme":
			next, err := applyKDLKeyword(s, kw, toks, i)
			if err != nil {
				return err
			}
			i = next
		case "shape", "node", "code":
			ns, ni, err := parseKDLShapeAt(toks, i)
			if kw == "code" && ns.Kind == model.ShapeBox {
				ns.Kind = model.ShapeCode
			}
			if err != nil {
				return err
			}
			s.Nodes = append(s.Nodes, ns)
			i = ni
		case "edge":
			es, ni, err := parseKDLEdgeAt(toks, i)
			if err != nil {
				return err
			}
			s.Edges = append(s.Edges, es)
			i = ni
		case "slide":
			return fmt.Errorf("slide needs its block on the same line: slide \"Title\" { ... }")
		default:
			return fmt.Errorf("unknown statement %q; use shape, edge, title, layout, gap, or padding", kw)
		}
	}
	return nil
}

func applyKDLKeyword(s *model.Spec, kw string, toks []kdlTok, i int) (int, error) {
	if i >= len(toks) || toks[i].typ == kdProp || toks[i].typ == kdArrow {
		return i, fmt.Errorf("%s needs a value, e.g. %s", kw, keywordExample(kw))
	}
	value := toks[i]
	value.key = kw
	value.vtyp = value.typ
	value.typ = kdProp
	if err := applyKDLProp(s, value); err != nil {
		return i, err
	}
	return i + 1, nil
}

func keywordExample(kw string) string {
	switch kw {
	case "layout":
		return "layout auto"
	case "style":
		return "style polished"
	case "theme":
		return "theme dark"
	case "padding":
		return "padding 24"
	}
	return "gap 32"
}

// shape box api "Label" icon=server layer=1
// shape api "Label"   (kind omitted → box)
func parseKDLShapeAt(toks []kdlTok, start int) (model.NodeSpec, int, error) {
	ns := model.NodeSpec{Kind: model.ShapeBox}
	var props []kdlTok
	i := start

	// Optional kind as first word
	rawKind := ""
	if i < len(toks) && toks[i].typ == kdWord && !isKDLStmt(toks[i].str) && isShapeName(toks[i].str) {
		rawKind = toks[i].str
		ns.Kind = model.NormalizeShape(model.ShapeKind(toks[i].str))
		i++
	}
	// id
	if i < len(toks) && toks[i].typ == kdWord && !isKDLStmt(toks[i].str) {
		ns.ID = toks[i].str
		i++
	}
	if i < len(toks) && toks[i].typ == kdString {
		ns.Label = toks[i].str
		i++
	}
	for ; i < len(toks); i++ {
		if toks[i].typ == kdArrow {
			continue
		}
		if toks[i].typ == kdProp {
			props = append(props, toks[i])
			continue
		}
		if toks[i].typ == kdWord && isKDLStmt(toks[i].str) {
			break
		}
		return ns, i, unexpectedShapeToken(ns, rawKind, toks[i])
	}
	if err := applyNodeProps(&ns, props); err != nil {
		if ns.ID != "" {
			return ns, i, fmt.Errorf("shape %q: %w", ns.ID, err)
		}
		return ns, i, err
	}
	applyShapeVariantDefaults(&ns, rawKind)
	if ns.ID == "" {
		return ns, i, fmt.Errorf("shape missing id")
	}
	if ns.Label == "" {
		ns.Label = ns.ID
	}
	return ns, i, nil
}

// unexpectedShapeToken explains a positional value that does not fit
// shape KIND ID "Label". An unknown kind otherwise silently becomes the ID.
func unexpectedShapeToken(ns model.NodeSpec, rawKind string, tok kdlTok) error {
	if rawKind == "" && ns.ID != "" && ns.Label == "" && tok.typ == kdWord {
		return fmt.Errorf("unknown shape kind %q before id %q; use one of: %s", ns.ID, tok.str, strings.Join(model.AllShapes(), ", "))
	}
	if ns.ID == "" {
		return fmt.Errorf("shape: unexpected %s; use shape KIND ID \"Label\" key=value", tokText(tok))
	}
	return fmt.Errorf("shape %q: unexpected %s; use shape KIND ID \"Label\" key=value (subtitle=\"...\" for a second line)", ns.ID, tokText(tok))
}

// applyNodeProps applies properties in source order, so a repeated or
// aliased property (layer then at, kind then shape) resolves like KDL: the
// last one wins.
func applyNodeProps(ns *model.NodeSpec, props []kdlTok) error {
	placementError := func(message, fix string) error {
		return &diag.IssueError{Issue: diag.Issue{Code: diag.CodeParse, Nodes: []string{ns.ID}, Message: message, Fix: fix}}
	}
	for _, v := range props {
		k := v.key
		switch k {
		case "id":
			ns.ID = v.str
		case "label":
			ns.Label = v.str
		case "subtitle":
			ns.Subtitle = v.str
		case "kind", "shape":
			ns.Kind = model.NormalizeShape(model.ShapeKind(v.str))
		case "icon":
			ns.Icon = v.str
		case "iconPos", "icon-pos", "iconpos":
			if !knownIconPosition(v.str) {
				return fmt.Errorf("%s must be one of %s, got %s", k, strings.Join(iconPositionNames, ", "), tokText(v))
			}
			ns.IconPos = model.ParseIconPosition(v.str)
		case "fill":
			ns.Fill = v.str
		case "stroke":
			ns.Stroke = v.str
		case "accent":
			ns.Accent = v.str
		case "parent":
			ns.Parent = v.str
		case "rightOf", "leftOf", "above", "below", "near":
			if strings.TrimSpace(v.str) == "" {
				return placementError(k+" needs a shape ID on the same slide", "Name a grid shape on this slide or remove "+k+".")
			}
			if ns.Relative != nil && ns.Relative.Direction != k {
				return placementError(fmt.Sprintf("choose one placement direction, got %s and %s", ns.Relative.Direction, k), "Keep only one relative placement property on this shape.")
			}
			ns.Relative = &model.RelativePlacement{Direction: k, Target: v.str}
		case "layer", "col", "column":
			n, err := propGrid(v)
			if err != nil {
				return err
			}
			ns.Layer = n
		case "row":
			n, err := propGrid(v)
			if err != nil {
				return err
			}
			ns.Row = n
		case "at":
			// at=layer,row — explicit grid slot (layer 0 is valid)
			layer, row, hasRow, err := parseGridSlot(v)
			if err != nil {
				return err
			}
			ns.AtSet = true
			ns.Layer = layer
			if hasRow {
				ns.Row = row
			}
		case "w", "h", "fontSize", "x", "y", "dx", "dy":
			n, err := propNumber(v)
			if err != nil {
				return err
			}
			switch k {
			case "w":
				ns.W = n
			case "h":
				ns.H = n
			case "fontSize":
				ns.FontSize = n
			case "x":
				ns.X = &n
			case "y":
				ns.Y = &n
			case "dx":
				ns.DX = n
			case "dy":
				ns.DY = n
			}
		case "allowOverlap", "allow-overlap", "overlap":
			allow, err := propOverlap(v)
			if err != nil {
				return err
			}
			ns.AllowOverlap = allow
		case "lang", "language":
			ns.CodeLang = v.str
		case "source", "body":
			ns.Code = v.str
		default:
			return fmt.Errorf("unknown shape property %q. See sceno docs spec for supported properties", k)
		}
	}
	if ns.Relative != nil {
		var positionKeys []string
		for _, v := range props {
			switch v.key {
			case "x", "y", "at", "layer", "col", "column", "row":
				positionKeys = append(positionKeys, v.key)
			}
		}
		if len(positionKeys) == 0 {
			return nil
		}
		relation := ns.Relative.Direction + "=" + ns.Relative.Target
		keys := strings.Join(positionKeys, ", ")
		return placementError("choose either "+relation+" or coordinates ("+keys+")",
			"Remove the coordinate properties ("+keys+") to keep "+relation+", or remove the relation.")
	}
	return nil
}

func applyShapeVariantDefaults(ns *model.NodeSpec, rawKind string) {
	if ns.Accent != "" || rawKind == "" {
		return
	}
	switch strings.ToLower(rawKind) {
	case "info":
		ns.Accent = "#3b82f6"
	case "warning", "warn":
		ns.Accent = "#f59e0b"
	case "tip", "hint":
		ns.Accent = "#10b981"
	}
}

func isShapeName(s string) bool {
	_, ok := shapeNames[strings.ToLower(s)]
	return ok
}

var shapeNames = func() map[string]bool {
	m := map[string]bool{}
	for _, n := range model.AllShapes() {
		m[n] = true
	}
	return m
}()

// edge api -> queue  |  edge e from=api to=queue
func parseKDLEdgeAt(toks []kdlTok, start int) (model.EdgeSpec, int, error) {
	es := model.EdgeSpec{}
	props := map[string]kdlTok{}
	labelSet := false
	i := start
	for ; i < len(toks); i++ {
		switch toks[i].typ {
		case kdProp:
			switch key := toks[i].key; key {
			case "from", "to", "label", "fromSide", "toSide", "color", "dashed":
				props[key] = toks[i]
			default:
				return es, i, fmt.Errorf("unknown edge property %q. See sceno docs spec for supported properties", key)
			}
		case kdString:
			if labelSet {
				return es, i, fmt.Errorf("edge %s -> %s: unexpected second label %s", es.From, es.To, tokText(toks[i]))
			}
			es.Label, labelSet = toks[i].str, true
		case kdArrow:
			// from -> to already captured
			continue
		case kdWord:
			if isKDLStmt(toks[i].str) {
				goto done
			}
			if es.From == "" {
				es.From = toks[i].str
			} else if es.To == "" {
				es.To = toks[i].str
			} else {
				return es, i, fmt.Errorf("edge %s -> %s: unexpected %q; write one edge statement per connection", es.From, es.To, toks[i].str)
			}
		default:
			return es, i, fmt.Errorf("edge: unexpected %s; use edge FROM -> TO \"Label\" key=value", tokText(toks[i]))
		}
	}
done:
	if v, ok := props["from"]; ok {
		es.From = v.str
	}
	if v, ok := props["to"]; ok {
		es.To = v.str
	}
	if v, ok := props["label"]; ok {
		es.Label = v.str
	}
	if v, ok := props["fromSide"]; ok {
		es.FromSide = model.Side(v.str)
	}
	if v, ok := props["toSide"]; ok {
		es.ToSide = model.Side(v.str)
	}
	if v, ok := props["color"]; ok {
		es.Color = v.str
	}
	if v, ok := props["dashed"]; ok {
		dashed, err := propBool(v)
		if err != nil {
			return es, i, fmt.Errorf("edge %s -> %s: %w", es.From, es.To, err)
		}
		es.Dashed = dashed
	}
	if es.From == "" || es.To == "" {
		return es, i, fmt.Errorf("edge needs from and to (use: edge api -> queue)")
	}
	return es, i, nil
}

func isKDLStmt(w string) bool {
	switch w {
	case "diagram", "title", "subtitle", "layout", "style", "gap", "padding", "slide", "shape", "node", "edge", "code", "theme":
		return true
	}
	return false
}

func applyKDLProp(s *model.Spec, p kdlTok) error {
	switch p.key {
	case "title":
		s.Title = p.str
	case "subtitle":
		s.Subtitle = p.str
	case "layout":
		s.Layout = model.LayoutMode(p.str)
	case "style":
		s.Style = model.RenderStyle(p.str)
	case "gap", "padding":
		n, err := propNumber(p)
		if err != nil {
			return fmt.Errorf("diagram %w", err)
		}
		if p.key == "gap" {
			s.Gap = n
		} else {
			s.Padding = n
		}
	case "slide":
		s.SlideAspect = p.str
	case "theme":
		s.Theme.Mode = p.str
	case "background", "bg":
		if strings.EqualFold(p.str, "transparent") {
			s.Theme.Transparent = true
		} else {
			if s.Theme.Vars == nil {
				s.Theme.Vars = map[string]string{}
			}
			s.Theme.Vars["background"] = p.str
		}
	case "transparent":
		transparent, err := propBool(p)
		if err != nil {
			return err
		}
		s.Theme.Transparent = transparent
	case "foreground", "fg":
		setThemeVar(s, "foreground", p.str)
	case "card":
		setThemeVar(s, "card", p.str)
	case "border":
		setThemeVar(s, "border", p.str)
	case "muted":
		setThemeVar(s, "muted", p.str)
	case "accent":
		setThemeVar(s, "accent", p.str)
	default:
		if name, ok := strings.CutPrefix(p.key, "var."); ok && name != "" {
			setThemeVar(s, name, p.str)
		} else {
			return fmt.Errorf("unknown diagram property %q. See sceno docs spec for supported properties", p.key)
		}
	}
	return nil
}

func setThemeVar(s *model.Spec, key, val string) {
	if val == "" {
		return
	}
	if s.Theme.Vars == nil {
		s.Theme.Vars = map[string]string{}
	}
	s.Theme.Vars[key] = val
}

func kdlTokStr(t kdlTok) string {
	if t.typ == kdString || t.typ == kdWord {
		return t.str
	}
	return ""
}

type kdKind int

const (
	kdWord kdKind = iota
	kdString
	kdNumber
	kdBool
	kdProp
	kdArrow
)

type kdlTok struct {
	typ  kdKind
	str  string
	num  float64
	bool bool
	key  string
	// vtyp is the value kind of a key=value property (typ is kdProp).
	vtyp kdKind
}

// readKDLQuoted decodes a string once, for both positional and property values.
// Keeping one scanner prevents escaped quotes from truncating code properties.
func readKDLQuoted(runes []rune, start int) (string, int, error) {
	var b strings.Builder
	for i := start + 1; i < len(runes); i++ {
		switch runes[i] {
		case '"':
			return b.String(), i + 1, nil
		case '\\':
			i++
			if i >= len(runes) {
				return "", i, fmt.Errorf("unterminated escape in quoted string")
			}
			switch runes[i] {
			case 'n':
				b.WriteByte('\n')
			case 't':
				b.WriteByte('\t')
			case 'r':
				b.WriteByte('\r')
			case 'b':
				b.WriteByte('\b')
			case 'f':
				b.WriteByte('\f')
			case '"', '\\', '/':
				b.WriteRune(runes[i])
			default:
				return "", i, fmt.Errorf("invalid escape \\%c in quoted string", runes[i])
			}
		default:
			b.WriteRune(runes[i])
		}
	}
	return "", len(runes), fmt.Errorf("unterminated quoted string")
}

func tokenizeKDLine(line string) ([]kdlTok, error) {
	var out []kdlTok
	runes := []rune(line)
	isArrow := func(i int) bool {
		return i+1 < len(runes) && runes[i] == '-' && runes[i+1] == '>'
	}
	for i := 0; i < len(runes); {
		if unicode.IsSpace(runes[i]) {
			i++
			continue
		}
		if isArrow(i) {
			out = append(out, kdlTok{typ: kdArrow, str: "->"})
			i += 2
			continue
		}
		if runes[i] == '"' {
			value, next, err := readKDLQuoted(runes, i)
			if err != nil {
				return nil, err
			}
			out = append(out, kdlTok{typ: kdString, str: value})
			i = next
			continue
		}
		start := i
		for i < len(runes) && !unicode.IsSpace(runes[i]) && runes[i] != '=' && runes[i] != '"' && !isArrow(i) {
			i++
		}
		word := string(runes[start:i])
		if i < len(runes) && runes[i] == '=' {
			i++
			if i < len(runes) && runes[i] == '"' {
				value, next, err := readKDLQuoted(runes, i)
				if err != nil {
					return nil, err
				}
				out = append(out, kdlTok{typ: kdProp, key: word, str: value, vtyp: kdString})
				i = next
				continue
			}
			start = i
			for i < len(runes) && !unicode.IsSpace(runes[i]) && !isArrow(i) {
				i++
			}
			tok, err := parseKDLValue(string(runes[start:i]))
			if err != nil {
				return nil, err
			}
			tok.key, tok.vtyp, tok.typ = word, tok.typ, kdProp
			out = append(out, tok)
			continue
		}
		tok, err := parseKDLValue(word)
		if err != nil {
			return nil, err
		}
		out = append(out, tok)
	}
	return out, nil
}

func parseKDLValue(s string) (kdlTok, error) {
	if strings.HasPrefix(s, `"`) && strings.HasSuffix(s, `"`) {
		return kdlTok{typ: kdString, str: strings.Trim(s, `"`)}, nil
	}
	if s == "true" {
		return kdlTok{typ: kdBool, bool: true}, nil
	}
	if s == "false" {
		return kdlTok{typ: kdBool, bool: false}, nil
	}
	// Out-of-range literals keep their ±Inf value so validation rejects them
	// instead of the property silently falling back to zero.
	if n, err := strconv.ParseFloat(s, 64); err == nil || errors.Is(err, strconv.ErrRange) {
		return kdlTok{typ: kdNumber, num: n, str: s}, nil
	}
	return kdlTok{typ: kdWord, str: s}, nil
}

// tokText renders a token for error messages.
func tokText(t kdlTok) string {
	kind := t.typ
	if kind == kdProp {
		if t.key == "" {
			return "property"
		}
		kind = t.vtyp
	}
	switch kind {
	case kdString:
		return fmt.Sprintf("string %q", t.str)
	case kdNumber:
		return fmt.Sprintf("number %s", t.str)
	case kdBool:
		return fmt.Sprintf("%t", t.bool)
	case kdArrow:
		return `"->"`
	}
	return fmt.Sprintf("%q", t.str)
}

// propNumber reads a numeric property. Quoted numerals are accepted; any other
// value is an error rather than a silent zero.
func propNumber(p kdlTok) (float64, error) {
	switch p.vtyp {
	case kdNumber:
		return p.num, nil
	case kdString:
		if n, err := strconv.ParseFloat(strings.TrimSpace(p.str), 64); err == nil || errors.Is(err, strconv.ErrRange) {
			return n, nil
		}
	}
	return 0, fmt.Errorf("%s must be a number, got %s", p.key, tokText(p))
}

// propGrid reads an integer grid index (layer, column, or row).
func propGrid(p kdlTok) (int, error) {
	n, err := propNumber(p)
	if err == nil {
		if index, ok := gridIndex(n); ok {
			return index, nil
		}
	}
	return 0, fmt.Errorf("%s must be an integer from 0 through %d, got %s", p.key, MaxGridCoordinate, tokText(p))
}

// gridIndex converts an integral value; out-of-range values are clamped just
// past the valid range so Validate reports them without integer overflow.
func gridIndex(n float64) (int, bool) {
	if math.IsNaN(n) || n != math.Trunc(n) {
		return 0, false
	}
	switch {
	case n < 0:
		return -1, true
	case n > MaxGridCoordinate:
		return MaxGridCoordinate + 1, true
	}
	return int(n), true
}

// parseGridSlot reads at=LAYER or at=LAYER,ROW.
func parseGridSlot(p kdlTok) (layer, row int, hasRow bool, err error) {
	text := p.str
	if p.vtyp == kdBool {
		text = ""
	}
	parts := strings.Split(text, ",")
	bad := fmt.Errorf("at must be LAYER,ROW with integers from 0 through %d, got %s", MaxGridCoordinate, tokText(p))
	if len(parts) > 2 {
		return 0, 0, false, bad
	}
	values := make([]int, len(parts))
	for i, part := range parts {
		n, perr := strconv.ParseFloat(strings.TrimSpace(part), 64)
		if perr != nil && !errors.Is(perr, strconv.ErrRange) {
			return 0, 0, false, bad
		}
		index, ok := gridIndex(n)
		if !ok {
			return 0, 0, false, bad
		}
		values[i] = index
	}
	if len(values) == 2 {
		return values[0], values[1], true, nil
	}
	return values[0], 0, false, nil
}

// propBool reads true/false, quoted or not.
func propBool(p kdlTok) (bool, error) {
	if p.vtyp == kdBool {
		return p.bool, nil
	}
	switch strings.ToLower(strings.TrimSpace(p.str)) {
	case "true":
		return true, nil
	case "false":
		return false, nil
	}
	return false, fmt.Errorf("%s must be true or false, got %s", p.key, tokText(p))
}

// propOverlap reads overlap=allow (or a boolean).
func propOverlap(p kdlTok) (bool, error) {
	if p.vtyp != kdBool && strings.EqualFold(strings.TrimSpace(p.str), "allow") {
		return true, nil
	}
	allow, err := propBool(p)
	if err != nil {
		return false, fmt.Errorf("%s must be allow, true, or false, got %s", p.key, tokText(p))
	}
	return allow, nil
}

var iconPositionNames = []string{
	string(model.IconTopLeft), string(model.IconTop), string(model.IconTopRight), string(model.IconCenter),
	string(model.IconBottomLeft), string(model.IconBottom), string(model.IconBottomRight),
}

// knownIconPosition reports whether ParseIconPosition recognizes s, which
// otherwise silently falls back to top-left.
func knownIconPosition(s string) bool {
	if model.ParseIconPosition(s) != model.IconTopLeft {
		return true
	}
	switch s {
	case "", "top-left", "topleft", "tl", "left-top":
		return true
	}
	return false
}
