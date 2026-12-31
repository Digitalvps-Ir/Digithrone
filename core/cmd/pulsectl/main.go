package main

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"encoding/json"
	"golang.org/x/crypto/chacha20poly1305"
	"io"
	"net"
	"os"
	"strconv"
	"time"
)

func must(e error) {
	if e != nil {
		os.Exit(1)
	}
}
func main() {
	var q struct {
		Port    int
		Key     string
		Request json.RawMessage
	}
	must(json.NewDecoder(os.Stdin).Decode(&q))
	k, e := base64.RawURLEncoding.DecodeString(q.Key)
	must(e)
	c, e := net.DialTimeout("tcp", "127.0.0.1:"+strconv.Itoa(q.Port), 2*time.Second)
	must(e)
	defer c.Close()
	c.SetDeadline(time.Now().Add(45 * time.Second))
	read := func(n int) []byte { b := make([]byte, n); _, e := io.ReadFull(c, b); must(e); return b }
	r := read(16)
	client := make([]byte, 16)
	_, e = rand.Read(client)
	must(e)
	key := func(dir string) []byte {
		h := hmac.New(sha256.New, k)
		h.Write([]byte("throne-api/1 " + dir))
		h.Write(r)
		h.Write(client)
		return h.Sum(nil)
	}
	tx, e := chacha20poly1305.New(key("c2s"))
	must(e)
	rx, e := chacha20poly1305.New(key("s2c"))
	must(e)
	head := binary.BigEndian.AppendUint32(nil, uint32(len(q.Request)+16))
	nonce := make([]byte, 12)
	_, e = c.Write(append(append([]byte{1}, client...), append(head, tx.Seal(nil, nonce, q.Request, head)...)...))
	must(e)
	head = read(4)
	n := binary.BigEndian.Uint32(head)
	if n > 64<<20 {
		os.Exit(1)
	}
	out, e := rx.Open(nil, nonce, read(int(n)), head)
	must(e)
	os.Stdout.Write(out)
}
