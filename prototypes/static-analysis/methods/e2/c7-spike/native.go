// Native client for TypeScript 7.1.1-rc's stdio JSON-RPC API. No Node runtime.
package main

import (
	"bufio"
	"encoding/binary"
	"encoding/json"
	"fmt"
	"io"
	"net/textproto"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

type object = map[string]any
type query struct {
	File, Style       string
	Position, Binding int
}
type session struct {
	in                io.Writer
	out               *bufio.Reader
	id                int
	snapshot, project json.RawMessage
	files             map[string][]byte
}

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func emit(v any)             { check(json.NewEncoder(os.Stdout).Encode(v)) }
func ms(t time.Time) float64 { return float64(time.Since(t)) / float64(time.Millisecond) }

func (s *session) rpc(method string, params object, target any) {
	s.id++
	req, err := json.Marshal(object{"jsonrpc": "2.0", "id": s.id, "method": method, "params": params})
	check(err)
	_, err = fmt.Fprintf(s.in, "Content-Length: %d\r\n\r\n%s", len(req), req)
	check(err)
	header, err := textproto.NewReader(s.out).ReadMIMEHeader()
	check(err)
	size, err := strconv.Atoi(header.Get("Content-Length"))
	check(err)
	if size < 0 || size > 64<<20 {
		panic("invalid frame length")
	}
	data := make([]byte, size)
	_, err = io.ReadFull(s.out, data)
	check(err)
	var response struct {
		ID            int
		Result, Error json.RawMessage
	}
	check(json.Unmarshal(data, &response))
	if response.ID != s.id || response.Error != nil {
		panic(fmt.Sprintf("%s: response %d %s", method, response.ID, response.Error))
	}
	if target != nil {
		check(json.Unmarshal(response.Result, target))
	}
}

func (s *session) request(method string, params object, target any) {
	params["snapshot"] = s.snapshot
	params["project"] = s.project
	s.rpc(method, params, target)
}

// protocol.js v9: the 64-byte header points to a table of 28-byte nodes.
// The first three words in a node are kind, full start and end (UTF-16).
var le = binary.LittleEndian

func (s *session) ast(path string) []byte {
	if cached := s.files[path]; cached != nil {
		return cached
	}
	var res struct{ Data []byte }
	s.request("getSourceFile", object{"file": path}, &res)
	b := res.Data
	if len(b) < 64 || b[3] != 9 {
		panic("missing AST or unsupported version: " + path)
	}
	offset := int(le.Uint32(b[40:]))
	if offset < 64 || offset > len(b) || (len(b)-offset)%28 != 0 {
		panic("invalid AST table")
	}
	s.files[path] = b
	return b
}
func table(b []byte) []byte  { return b[le.Uint32(b[40:]):] }
func fileID(b []byte) string { return fmt.Sprintf("#%d", le.Uint64(b[44:])) }

func (s *session) declaration(file string, pos int) object {
	type symbol struct {
		Name, ValueDeclaration string
		Flags                  uint32
		Reference              json.RawMessage
	}
	var sym symbol
	s.request("getSymbolAtPosition", object{"file": file, "position": pos}, &sym)
	if sym.Flags&(1<<21) != 0 { // SymbolFlags.Alias
		ref := sym.Reference
		sym = symbol{}
		s.request("getAliasedSymbol", object{"symbol": ref}, &sym)
	}
	if sym.ValueDeclaration == "" {
		return nil
	}
	parts := strings.SplitN(sym.ValueDeclaration, ".", 4)
	if len(parts) != 4 {
		panic("invalid declaration handle")
	}
	index, err := strconv.Atoi(parts[0])
	check(err)
	kind, err := strconv.Atoi(parts[1])
	check(err)
	b := s.ast(parts[3])
	nodes := table(b)
	if parts[2] != fileID(b) || index <= 0 || index >= len(nodes)/28 {
		panic("wrong AST for declaration")
	}
	node := nodes[index*28:]
	if int(le.Uint32(node)) != kind {
		panic("wrong declaration kind")
	}
	return object{"file": parts[3], "start": le.Uint32(node[4:]), "end": le.Uint32(node[8:]), "name": sym.Name}
}

func (s *session) resolve(q query) object {
	if q.Style == "" {
		return object{"declaration": s.declaration(q.File, q.Position)}
	}
	b := s.ast(q.File)
	nodes := table(b)
	for i := 1; i < len(nodes)/28; i++ {
		n := nodes[i*28:]
		if le.Uint32(n) != 10 || q.Position < int(le.Uint32(n[4:])) || q.Position >= int(le.Uint32(n[8:])) {
			continue
		} // SyntaxKind.StringLiteral
		var resolution struct{ ResolvedFileName string }
		s.request("getResolvedModuleFromModuleSpecifier", object{"moduleSpecifier": fmt.Sprintf("%d.%s", i, fileID(b))}, &resolution)
		return object{"module": resolution.ResolvedFileName}
	}
	panic("no module string at requested position")
}

func main() {
	if len(os.Args) != 4 {
		panic("usage: native /path/to/tsc project-dir 'queries-json'")
	}
	var queries []query
	check(json.Unmarshal([]byte(os.Args[3]), &queries))
	cmd := exec.Command(os.Args[1], "--api", "--async", "--cwd", os.Args[2], "--useCaseSensitiveFileNames=true")
	in, err := cmd.StdinPipe()
	check(err)
	out, err := cmd.StdoutPipe()
	check(err)
	cmd.Stderr = os.Stderr
	started := time.Now()
	check(cmd.Start())
	defer cmd.Process.Kill()
	s := session{in: in, out: bufio.NewReader(out), files: map[string][]byte{}}
	s.rpc("initialize", nil, nil)
	var snapshot struct {
		Snapshot json.RawMessage
		Projects []struct {
			Handle         json.RawMessage
			ConfigFileName string
		}
	}
	config := filepath.Join(os.Args[2], "tsconfig.json")
	s.rpc("createSnapshot", object{"openProjects": []string{config}}, &snapshot)
	if len(snapshot.Projects) != 1 || snapshot.Projects[0].ConfigFileName != config {
		panic("unexpected tsconfig project")
	}
	s.snapshot = snapshot.Snapshot
	s.project = snapshot.Projects[0].Handle
	emit(object{"load_ms": ms(started)})
	for _, q := range queries {
		start := time.Now()
		result := s.resolve(q)
		emit(object{"answer": result, "ms": ms(start)})
	}
	// Additional binding lookups for the scorer, outside all query timings.
	bindings := make([]object, len(queries))
	for i, q := range queries {
		if q.Style == "named" || q.Style == "default" {
			bindings[i] = s.declaration(q.File, q.Binding)
		}
	}
	var files []string
	s.request("getSourceFileNames", object{}, &files)
	var syntaxErrors []struct{ FileName string }
	s.request("getSyntacticDiagnostics", object{}, &syntaxErrors)
	emit(object{"files": files, "bindings": bindings, "syntaxErrors": syntaxErrors})
	// Keep the measured session alive until the harness samples its RSS.
	_, err = io.Copy(io.Discard, os.Stdin)
	check(err)
	s.rpc("release", object{"snapshot": s.snapshot}, nil)
	check(in.Close())
	check(cmd.Wait())
}
