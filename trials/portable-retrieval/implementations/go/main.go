// CompactDelivery implements the selected-closure boundary in delivery.allium.
// It has no graph traversal, filesystem lookup, or subprocess API.
package main

import (
	"bufio"
	"bytes"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"fmt"
	"io"
	"os"
	"sort"
	"strconv"
	"strings"
	"unicode/utf16"
	"unicode/utf8"
)

type object = map[string]any

const maxInteger int64 = 9007199254740991

// A strict parser avoids duplicate-key overwrite, Unicode replacement and
// implicit floating-point conversion. Only this parser creates input values.
type parser struct {
	data []byte
	pos  int
}

func parseJSON(data []byte) (any, error) {
	if !utf8.Valid(data) {
		return nil, fmt.Errorf("JSON is not valid UTF-8")
	}
	p := parser{data: data}
	v, err := p.value(0)
	if err != nil {
		return nil, err
	}
	p.space()
	if p.pos != len(data) {
		return nil, fmt.Errorf("trailing JSON data at byte %d", p.pos)
	}
	return v, nil
}

func (p *parser) space() {
	for p.pos < len(p.data) && strings.ContainsRune(" \t\r\n", rune(p.data[p.pos])) {
		p.pos++
	}
}
func (p *parser) consume(c byte) bool {
	if p.pos < len(p.data) && p.data[p.pos] == c {
		p.pos++
		return true
	}
	return false
}
func (p *parser) value(depth int) (any, error) {
	p.space()
	if p.pos == len(p.data) {
		return nil, fmt.Errorf("expected JSON value")
	}
	switch p.data[p.pos] {
	case '{', '[':
		depth++
		if depth > 64 {
			return nil, fmt.Errorf("JSON container depth exceeds 64")
		}
		if p.consume('{') {
			out := object{}
			p.space()
			if p.consume('}') {
				return out, nil
			}
			for {
				p.space()
				key, err := p.text()
				if err != nil {
					return nil, err
				}
				if _, found := out[key]; found {
					return nil, fmt.Errorf("duplicate object key")
				}
				p.space()
				if !p.consume(':') {
					return nil, fmt.Errorf("expected colon")
				}
				v, err := p.value(depth)
				if err != nil {
					return nil, err
				}
				out[key] = v
				p.space()
				if p.consume('}') {
					return out, nil
				}
				if !p.consume(',') {
					return nil, fmt.Errorf("expected comma or closing brace")
				}
			}
		}
		p.pos++ // opening bracket
		out := make([]any, 0)
		p.space()
		if p.consume(']') {
			return out, nil
		}
		for {
			v, err := p.value(depth)
			if err != nil {
				return nil, err
			}
			out = append(out, v)
			p.space()
			if p.consume(']') {
				return out, nil
			}
			if !p.consume(',') {
				return nil, fmt.Errorf("expected comma or closing bracket")
			}
		}
	case '"':
		return p.text()
	case 'n', 't', 'f':
		for _, item := range []struct {
			word  string
			value any
		}{{"null", nil}, {"true", true}, {"false", false}} {
			if bytes.HasPrefix(p.data[p.pos:], []byte(item.word)) {
				p.pos += len(item.word)
				return item.value, nil
			}
		}
		return nil, fmt.Errorf("invalid JSON literal")
	default:
		start := p.pos
		p.consume('-')
		if !p.consume('0') {
			if p.pos == len(p.data) || p.data[p.pos] < '1' || p.data[p.pos] > '9' {
				return nil, fmt.Errorf("expected integer")
			}
			for p.pos < len(p.data) && p.data[p.pos] >= '0' && p.data[p.pos] <= '9' {
				p.pos++
			}
		}
		if p.pos < len(p.data) && strings.ContainsRune(".eE0123456789", rune(p.data[p.pos])) {
			return nil, fmt.Errorf("only decimal integer tokens without leading zeros are allowed")
		}
		n, err := strconv.ParseInt(string(p.data[start:p.pos]), 10, 64)
		if err != nil || n < -maxInteger || n > maxInteger {
			return nil, fmt.Errorf("integer is outside the safe range")
		}
		return n, nil // ParseInt normalizes -0 to 0.
	}
}
func (p *parser) hexRune() (rune, error) {
	if len(p.data)-p.pos < 4 {
		return 0, fmt.Errorf("incomplete Unicode escape")
	}
	for _, c := range p.data[p.pos : p.pos+4] {
		if !(c >= '0' && c <= '9') && !(c >= 'a' && c <= 'f') && !(c >= 'A' && c <= 'F') {
			return 0, fmt.Errorf("invalid Unicode escape")
		}
	}
	n, err := strconv.ParseUint(string(p.data[p.pos:p.pos+4]), 16, 16)
	if err != nil {
		return 0, fmt.Errorf("invalid Unicode escape")
	}
	p.pos += 4
	return rune(n), nil
}
func (p *parser) text() (string, error) {
	if !p.consume('"') {
		return "", fmt.Errorf("expected JSON string")
	}
	var out strings.Builder
	for p.pos < len(p.data) {
		c := p.data[p.pos]
		p.pos++
		if c == '"' {
			return out.String(), nil
		}
		if c < 0x20 {
			return "", fmt.Errorf("unescaped control character")
		}
		if c != '\\' {
			// Global UTF-8 validation allows these original bytes to be copied.
			out.WriteByte(c)
			continue
		}
		if p.pos == len(p.data) {
			return "", fmt.Errorf("incomplete string escape")
		}
		c = p.data[p.pos]
		p.pos++
		switch c {
		case '"', '\\', '/':
			out.WriteByte(c)
		case 'b':
			out.WriteByte('\b')
		case 'f':
			out.WriteByte('\f')
		case 'n':
			out.WriteByte('\n')
		case 'r':
			out.WriteByte('\r')
		case 't':
			out.WriteByte('\t')
		case 'u':
			r, err := p.hexRune()
			if err != nil {
				return "", err
			}
			if r >= 0xd800 && r <= 0xdbff {
				if !p.consume('\\') || !p.consume('u') {
					return "", fmt.Errorf("unpaired high surrogate")
				}
				low, err := p.hexRune()
				if err != nil || low < 0xdc00 || low > 0xdfff {
					return "", fmt.Errorf("unpaired high surrogate")
				}
				r = utf16.DecodeRune(r, low)
			} else if r >= 0xdc00 && r <= 0xdfff {
				return "", fmt.Errorf("unpaired low surrogate")
			}
			out.WriteRune(r)
		default:
			return "", fmt.Errorf("invalid string escape")
		}
	}
	return "", fmt.Errorf("unterminated JSON string")
}

// Valid UTF-8 byte order equals Unicode scalar order. All encodings use the
// same scalar-safe string encoder; pretty ASCII encoding alone sets budgets.
func appendString(out []byte, s string, ascii bool) []byte {
	const digits = "0123456789abcdef"
	hex4 := func(r rune) {
		out = append(out, '\\', 'u', digits[(r>>12)&15], digits[(r>>8)&15], digits[(r>>4)&15], digits[r&15])
	}
	out = append(out, '"')
	for _, r := range s {
		switch r {
		case '"', '\\':
			out = append(out, '\\', byte(r))
		case '\b':
			out = append(out, '\\', 'b')
		case '\f':
			out = append(out, '\\', 'f')
		case '\n':
			out = append(out, '\\', 'n')
		case '\r':
			out = append(out, '\\', 'r')
		case '\t':
			out = append(out, '\\', 't')
		default:
			if r < 0x20 || (ascii && r >= 0x7f) {
				if r > 0xffff {
					hi, low := utf16.EncodeRune(r)
					hex4(hi)
					hex4(low)
				} else {
					hex4(r)
				}
			} else {
				out = utf8.AppendRune(out, r)
			}
		}
	}
	return append(out, '"')
}
func appendJSON(out []byte, value any, ascii, pretty bool, depth int) []byte {
	indent := func(n int) {
		out = append(out, '\n')
		for i := 0; i < n*2; i++ {
			out = append(out, ' ')
		}
	}
	switch v := value.(type) {
	case nil:
		return append(out, "null"...)
	case bool:
		return strconv.AppendBool(out, v)
	case int64:
		return strconv.AppendInt(out, v, 10)
	case string:
		return appendString(out, v, ascii)
	case []any:
		out = append(out, '[')
		for i, item := range v {
			if i > 0 {
				out = append(out, ',')
			}
			if pretty {
				indent(depth + 1)
			}
			out = appendJSON(out, item, ascii, pretty, depth+1)
		}
		if pretty && len(v) > 0 {
			indent(depth)
		}
		return append(out, ']')
	case object:
		keys := make([]string, 0, len(v))
		for key := range v {
			keys = append(keys, key)
		}
		sort.Strings(keys)
		out = append(out, '{')
		for i, key := range keys {
			if i > 0 {
				out = append(out, ',')
			}
			if pretty {
				indent(depth + 1)
			}
			out = appendString(out, key, ascii)
			out = append(out, ':')
			if pretty {
				out = append(out, ' ')
			}
			out = appendJSON(out, v[key], ascii, pretty, depth+1)
		}
		if pretty && len(keys) > 0 {
			indent(depth)
		}
		return append(out, '}')
	default:
		panic("internal value outside the JSON profile")
	}
}
func canonical(v any, ascii bool) []byte { return appendJSON(nil, v, ascii, false, 0) }
func wireSize(v any) int                 { return len(appendJSON(nil, v, true, true, 0)) + 1 }
func digest(v any) string                { h := sha256.Sum256(canonical(v, true)); return hex.EncodeToString(h[:]) }
func withoutID(v object) object {
	out := object{}
	for k, x := range v {
		if k != "id" {
			out[k] = x
		}
	}
	return out
}
func seal(v object) object    { out := withoutID(v); out["id"] = digest(out); return out }
func validSeal(v object) bool { id, ok := v["id"].(string); return ok && id == digest(withoutID(v)) }
func equalJSON(a, b any) bool { return bytes.Equal(canonical(a, true), canonical(b, true)) }

type failure struct{ code, message string }

func (f *failure) Error() string      { return f.message }
func fail(code, message string) error { return &failure{code, message} }
func keysAre(v object, keys ...string) bool {
	if len(v) != len(keys) {
		return false
	}
	for _, key := range keys {
		if _, ok := v[key]; !ok {
			return false
		}
	}
	return true
}
func nonempty(v any) bool { s, ok := v.(string); return ok && s != "" }
func hexID(v any, sizes ...int) bool {
	s, ok := v.(string)
	if !ok {
		return false
	}
	sizeOK := false
	for _, size := range sizes {
		sizeOK = sizeOK || len(s) == size
	}
	if !sizeOK {
		return false
	}
	for _, c := range s {
		if !(c >= '0' && c <= '9') && !(c >= 'a' && c <= 'f') {
			return false
		}
	}
	return true
}
func sortedStrings(v any, nonemptyItems, nonemptyList bool) bool {
	items, ok := v.([]any)
	if !ok || (nonemptyList && len(items) == 0) {
		return false
	}
	previous := ""
	for i, item := range items {
		s, ok := item.(string)
		if !ok || (nonemptyItems && s == "") || (i > 0 && previous >= s) {
			return false
		}
		previous = s
	}
	return true
}

var queryKeys = []string{"graph_fingerprint", "basis_id", "purpose", "focus", "max_definitions"}

func query(v object) object {
	out := object{}
	for _, k := range queryKeys {
		out[k] = v[k]
	}
	return out
}
func validQuery(v object) bool {
	if !hexID(v["graph_fingerprint"], 64) || (v["basis_id"] != nil && !hexID(v["basis_id"], 40, 64)) {
		return false
	}
	purpose, ok := v["purpose"].(string)
	if !ok {
		return false
	}
	switch purpose {
	case "design", "implementation", "policy", "impact", "history":
	default:
		return false
	}
	if !sortedStrings(v["focus"], true, true) {
		return false
	}
	if v["max_definitions"] != nil {
		n, ok := v["max_definitions"].(int64)
		if !ok || n <= 0 {
			return false
		}
	}
	return true
}
func validBudget(v any) bool { n, ok := v.(int64); return ok && n >= 2048 && n <= 1048576 }

type selected struct {
	value       object
	descriptors []any
	texts       map[string]string
	queryID     string
}

func validateSelection(value any) (*selected, error) {
	v, ok := value.(object)
	bad := func() (*selected, error) { return nil, fail("invalid_selection", "selection shape or seal is invalid") }
	if !ok || !keysAre(v, "schema", "graph_fingerprint", "basis_id", "purpose", "focus", "max_definitions", "scope", "nodes", "edges", "complete", "frontier", "id") || v["schema"] != "intent-selected-context/1" || !validQuery(v) || !sortedStrings(v["scope"], false, false) {
		return bad()
	}
	nodes, nodesOK := v["nodes"].([]any)
	edges, edgesOK := v["edges"].([]any)
	frontier, frontierOK := v["frontier"].([]any)
	complete, completeOK := v["complete"].(bool)
	if !nodesOK || !edgesOK || !frontierOK || !completeOK || complete != (len(frontier) == 0) {
		return bad()
	}
	for _, entry := range edges {
		if _, ok := entry.(object); !ok {
			return bad()
		}
	}
	for _, entry := range frontier {
		m, ok := entry.(object)
		if !ok || !nonempty(m["reason"]) {
			return bad()
		}
	}
	ids := map[string]bool{}
	for _, entry := range nodes {
		n, ok := entry.(object)
		if !ok || !keysAre(n, "id", "kind", "provenance", "data") || !nonempty(n["kind"]) || !nonempty(n["provenance"]) {
			return bad()
		}
		id, idOK := n["id"].(string)
		data, dataOK := n["data"].(object)
		if !idOK || utf8.RuneCountInString(id) < 1 || utf8.RuneCountInString(id) > 128 || ids[id] || !dataOK {
			return bad()
		}
		ids[id] = true
		if n["kind"] == "definition" {
			body, bodyOK := data["body"].(object)
			if !bodyOK || !nonempty(data["intent_id"]) || !nonempty(body["kind"]) {
				return bad()
			}
		}
	}
	if !validSeal(v) {
		return bad()
	}
	s := &selected{value: v, texts: map[string]string{}, descriptors: make([]any, 0, len(nodes)), queryID: digest(query(v))}
	focus := map[string]bool{}
	for _, f := range v["focus"].([]any) {
		focus[f.(string)] = true
	}
	type descriptor struct {
		priority int
		kind, id string
		value    object
	}
	ordered := make([]descriptor, 0, len(nodes))
	for _, entry := range nodes {
		n := entry.(object)
		data := n["data"].(object)
		id, kind := n["id"].(string), n["kind"].(string)
		label := ""
		for _, k := range []string{"intent_id", "goal_id", "target_id", "path"} {
			if nonempty(data[k]) {
				label = data[k].(string)
				break
			}
		}
		if record, ok := data["record"].(object); label == "" && ok && nonempty(record["subject_id"]) {
			label = record["subject_id"].(string)
		}
		if label == "" {
			label = kind
		}
		priority := 2
		if kind == "definition" {
			priority = 1
			if focus[data["intent_id"].(string)] {
				priority = 0
			}
			label = data["body"].(object)["kind"].(string) + " " + label
		}
		runes := []rune(label)
		truncated := len(runes) > 160
		if truncated {
			label = string(runes[:160])
		}
		text := string(canonical(n, false))
		s.texts[id] = text
		d := object{"ref": id, "kind": kind, "provenance": n["provenance"], "label": label, "label_truncated": truncated, "bytes": int64(len(text))}
		ordered = append(ordered, descriptor{priority, kind, id, d})
	}
	sort.Slice(ordered, func(i, j int) bool {
		a, b := ordered[i], ordered[j]
		if a.priority != b.priority {
			return a.priority < b.priority
		}
		if a.kind != b.kind {
			return a.kind < b.kind
		}
		return a.id < b.id
	})
	for _, d := range ordered {
		s.descriptors = append(s.descriptors, d.value)
	}
	return s, nil
}
func authority() object {
	return object{"adopt": false, "merge": false, "deploy": false, "external_actions": false}
}
func makeCursor(queryID, resource string, offset int) string {
	v := seal(object{"query_id": queryID, "resource": resource, "offset": int64(offset)})
	return base64.RawURLEncoding.EncodeToString(canonical(v, false))
}

// Nonterminal sizes are monotone: the payload only grows, the seal is fixed
// width, and decimal offsets/base64 cursors never shrink. Terminal responses
// have no cursor and may be smaller, so they are tried independently first.
func longestPrefix(total, budget int, build func(int) object) (object, error) {
	full := build(total)
	if wireSize(full) <= budget {
		return full, nil
	}
	lo, hi := 1, total-1
	var best object
	for lo <= hi {
		mid := lo + (hi-lo)/2
		candidate := build(mid)
		if wireSize(candidate) <= budget {
			best = candidate
			lo = mid + 1
		} else {
			hi = mid - 1
		}
	}
	if best == nil {
		return nil, fail("budget_too_small", "budget cannot fit a progressing prefix or empty terminal envelope")
	}
	return best, nil
}
func prepare(s *selected, budget int64) (object, error) {
	v := s.value
	frontier := v["frontier"].([]any)
	reasons := object{}
	for _, entry := range frontier {
		reason := entry.(object)["reason"].(string)
		count, _ := reasons[reason].(int64)
		reasons[reason] = count + 1
	}
	closure := object{"complete": v["complete"], "scope_count": int64(len(v["scope"].([]any))), "node_count": int64(len(s.descriptors)), "edge_count": int64(len(v["edges"].([]any))), "frontier_count": int64(len(frontier)), "frontier_reasons": reasons}
	return longestPrefix(len(s.descriptors), int(budget), func(end int) object {
		var cursor any
		if end < len(s.descriptors) {
			cursor = makeCursor(s.queryID, "index", end)
		}
		out := query(v)
		out["schema"] = "intent-agent-context/3"
		out["max_bytes"] = budget
		out["query_id"] = s.queryID
		out["closure"] = closure
		out["authority"] = authority()
		out["index"] = object{"items": s.descriptors[:end], "offset": int64(0), "total": int64(len(s.descriptors)), "next_cursor": cursor}
		return seal(out)
	})
}

// Structural checks run even for stale packets, for which old node bodies
// are unavailable. Current packets additionally require exact regeneration.
func validatePacket(value any) (object, error) {
	v, ok := value.(object)
	bad := func() (object, error) {
		return nil, fail("invalid_packet", "packet shape, identity, or declared budget is invalid")
	}
	if !ok || !keysAre(v, "schema", "graph_fingerprint", "basis_id", "purpose", "focus", "max_definitions", "max_bytes", "query_id", "closure", "authority", "index", "id") || v["schema"] != "intent-agent-context/3" || !validQuery(v) || !validBudget(v["max_bytes"]) || v["query_id"] != digest(query(v)) || !validSeal(v) || !equalJSON(v["authority"], authority()) {
		return bad()
	}
	closure, closureOK := v["closure"].(object)
	index, indexOK := v["index"].(object)
	if !closureOK || !indexOK || !keysAre(closure, "complete", "scope_count", "node_count", "edge_count", "frontier_count", "frontier_reasons") || !keysAre(index, "offset", "total", "items", "next_cursor") {
		return bad()
	}
	for _, key := range []string{"scope_count", "node_count", "edge_count", "frontier_count"} {
		count, ok := closure[key].(int64)
		if !ok || count < 0 {
			return bad()
		}
	}
	complete, completeOK := closure["complete"].(bool)
	frontierCount := closure["frontier_count"].(int64)
	reasons, reasonsOK := closure["frontier_reasons"].(object)
	if !completeOK || complete != (frontierCount == 0) || !reasonsOK {
		return bad()
	}
	sum := int64(0)
	for reason, value := range reasons {
		count, ok := value.(int64)
		if reason == "" || !ok || count <= 0 || count > frontierCount-sum {
			return bad()
		}
		sum += count
	}
	if sum != frontierCount {
		return bad()
	}
	offset, offsetOK := index["offset"].(int64)
	total, totalOK := index["total"].(int64)
	items, itemsOK := index["items"].([]any)
	if !offsetOK || offset != 0 || !totalOK || total != closure["node_count"] || !itemsOK || int64(len(items)) > total {
		return bad()
	}
	if index["next_cursor"] != nil {
		if _, ok := index["next_cursor"].(string); !ok {
			return bad()
		}
	}
	if wireSize(v) > int(v["max_bytes"].(int64)) {
		return bad()
	}
	return v, nil
}
func matchingPins(s *selected, p object) bool {
	return s.value["graph_fingerprint"] == p["graph_fingerprint"] && s.value["basis_id"] == p["basis_id"]
}
func regenerate(s *selected, p object) error {
	expected, err := prepare(s, p["max_bytes"].(int64))
	if err != nil || !equalJSON(p, expected) {
		return fail("invalid_packet", "packet differs from regeneration using the supplied selection")
	}
	return nil
}
func cursorOffset(value any, queryID, resource string, total int) (int, error) {
	if value == nil {
		return 0, nil
	}
	bad := func() (int, error) {
		return 0, fail("invalid_cursor", "cursor spelling, identity, resource, or position is invalid")
	}
	text, ok := value.(string)
	if !ok || len(text) == 0 || len(text) > 16384 {
		return bad()
	}
	for _, c := range text {
		if !(c >= 'A' && c <= 'Z') && !(c >= 'a' && c <= 'z') && !(c >= '0' && c <= '9') && c != '_' && c != '-' {
			return bad()
		}
	}
	raw, err := base64.RawURLEncoding.Strict().DecodeString(text)
	if err != nil || base64.RawURLEncoding.EncodeToString(raw) != text {
		return bad()
	}
	decoded, err := parseJSON(raw)
	if err != nil {
		return bad()
	}
	v, ok := decoded.(object)
	if !ok || !keysAre(v, "query_id", "resource", "offset", "id") || !validSeal(v) || v["query_id"] != queryID || v["resource"] != resource || !bytes.Equal(raw, canonical(v, false)) {
		return bad()
	}
	n, ok := v["offset"].(int64)
	if !ok || n < 0 || n >= int64(total) {
		return bad()
	}
	return int(n), nil
}
func read(s *selected, packetValue any, resource string, cursor any, budget int64) (object, error) {
	p, err := validatePacket(packetValue)
	if err != nil {
		return nil, err
	}
	if !matchingPins(s, p) {
		return nil, fail("stale_context", "packet graph or accepted basis differs from the supplied current selection")
	}
	if err := regenerate(s, p); err != nil {
		return nil, err
	}
	var items []any
	var text []rune
	encoding := "json-items"
	switch resource {
	case "index":
		items = s.descriptors
	case "scope", "edges", "frontier":
		items = s.value[resource].([]any)
	default:
		if !strings.HasPrefix(resource, "node:") {
			return nil, fail("unknown_resource", "resource is not in the selected context")
		}
		body, ok := s.texts[strings.TrimPrefix(resource, "node:")]
		if !ok {
			return nil, fail("unknown_resource", "node is not in the selected context")
		}
		text = []rune(body)
		encoding = "json-text"
	}
	total := len(items)
	if encoding == "json-text" {
		total = len(text)
	}
	offset, err := cursorOffset(cursor, s.queryID, resource, total)
	if err != nil {
		return nil, err
	}
	return longestPrefix(total-offset, int(budget), func(count int) object {
		end := offset + count
		var next any
		if end < total {
			next = makeCursor(s.queryID, resource, end)
		}
		out := object{"schema": "intent-context-page/1", "packet_id": p["id"], "query_id": s.queryID, "graph_fingerprint": s.value["graph_fingerprint"], "resource": resource, "max_bytes": budget, "encoding": encoding, "offset": int64(offset), "total": int64(total), "next_cursor": next}
		if encoding == "json-text" {
			out["text"] = string(text[offset:end])
		} else {
			out["items"] = items[offset:end]
		}
		return seal(out)
	})
}
func check(s *selected, packetValue any) (object, error) {
	p, err := validatePacket(packetValue)
	if err != nil {
		return nil, err
	}
	if matchingPins(s, p) {
		if err := regenerate(s, p); err != nil {
			return nil, err
		}
	}
	reasons := make([]any, 0, 3)
	if s.value["basis_id"] != p["basis_id"] {
		reasons = append(reasons, "accepted_basis_changed")
	}
	if s.value["graph_fingerprint"] != p["graph_fingerprint"] {
		reasons = append(reasons, "graph_changed")
	}
	if !p["closure"].(object)["complete"].(bool) {
		reasons = append(reasons, "incomplete_context")
	}
	status := "current"
	if len(reasons) > 0 {
		status = "stale"
	}
	return object{"schema": "intent-context-check/1", "packet_id": p["id"], "status": status, "reasons": reasons, "authority": "read-only-preflight; adoption must recheck the live registry"}, nil
}
func dispatch(value any) (object, error) {
	v, ok := value.(object)
	if !ok {
		return nil, fail("invalid_input", "request must be a JSON object")
	}
	op, ok := v["op"].(string)
	if !ok {
		return nil, fail("invalid_input", "request needs an operation")
	}
	required := []string{"op", "selection"}
	optional := []string{}
	switch op {
	case "prepare":
		optional = []string{"max_bytes"}
	case "read":
		required = append(required, "packet", "resource")
		optional = []string{"cursor", "max_bytes"}
	case "check":
		required = append(required, "packet")
	default:
		return nil, fail("invalid_input", "unknown operation")
	}
	allowed := map[string]bool{}
	for _, k := range required {
		if _, ok := v[k]; !ok {
			return nil, fail("invalid_input", "missing request field: "+k)
		}
		allowed[k] = true
	}
	for _, k := range optional {
		allowed[k] = true
	}
	for k := range v {
		if !allowed[k] {
			return nil, fail("invalid_input", "unknown request field: "+k)
		}
	}
	budget := int64(16384)
	if b, exists := v["max_bytes"]; exists {
		if !validBudget(b) {
			return nil, fail("invalid_input", "max_bytes must be an integer in 2048..1048576")
		}
		budget = b.(int64)
	}
	resource := ""
	if op == "read" {
		var ok bool
		resource, ok = v["resource"].(string)
		if !ok {
			return nil, fail("invalid_input", "resource must be a string")
		}
	}
	s, err := validateSelection(v["selection"])
	if err != nil {
		return nil, err
	}
	switch op {
	case "prepare":
		return prepare(s, budget)
	case "read":
		return read(s, v["packet"], resource, v["cursor"], budget)
	default:
		return check(s, v["packet"])
	}
}
func respond(line []byte) object {
	v, err := parseJSON(line)
	var out object
	if err == nil {
		out, err = dispatch(v)
	}
	if err == nil {
		return out
	}
	code := "invalid_input"
	if f, ok := err.(*failure); ok {
		code = f.code
	}
	return object{"error": object{"code": code, "message": err.Error()}}
}
func main() {
	input := bufio.NewReader(os.Stdin)
	output := bufio.NewWriter(os.Stdout)
	for {
		line, err := input.ReadBytes('\n')
		if len(line) > 0 {
			result := append(canonical(respond(line), true), '\n')
			if _, writeErr := output.Write(result); writeErr != nil {
				return
			}
			if flushErr := output.Flush(); flushErr != nil {
				return
			}
		}
		if err != nil {
			if err != io.EOF {
				fmt.Fprintln(os.Stderr, "request stream:", err)
			}
			return
		}
	}
}
