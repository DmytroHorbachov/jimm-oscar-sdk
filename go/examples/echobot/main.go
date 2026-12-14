// Command echobot answers every message with its own text.
//
//	JIMM_UIN=... JIMM_PASSWORD=... go run ./examples/echobot
//
// Optional: JIMM_HOST (default 127.0.0.1), JIMM_PORT (5190), JIMM_TLS=1,
// JIMM_OSCAR_LIB (path to libjimm_oscar_c).
package main

import (
	"context"
	"errors"
	"log"
	"os"
	"os/signal"
	"strconv"
	"syscall"

	jimmoscar "github.com/DmytroHorbachov/jimm-oscar-sdk/go"
)

func main() {
	host := env("JIMM_HOST", "127.0.0.1")
	port, _ := strconv.Atoi(env("JIMM_PORT", "5190"))
	uin, err := strconv.ParseUint(os.Getenv("JIMM_UIN"), 10, 32)
	if err != nil {
		log.Fatal("set JIMM_UIN and JIMM_PASSWORD")
	}

	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()

	client, err := jimmoscar.Connect(host, uint16(port), uint32(uin), os.Getenv("JIMM_PASSWORD"),
		&jimmoscar.Options{TLS: os.Getenv("JIMM_TLS") == "1"})
	if err != nil {
		log.Fatal(err)
	}
	defer client.Close()
	log.Printf("signed on as %d", client.UIN())

	for ev, err := range client.Events(ctx) {
		if err != nil {
			log.Fatal(err)
		}
		switch ev.Type {
		case jimmoscar.EventMessage:
			if ev.Kind == "auto_reply" {
				continue // never answer automatic replies
			}
			if err := client.SendMessage(ev.Sender, "echo: "+ev.Text); err != nil {
				if errors.Is(err, jimmoscar.ErrTimeout) {
					log.Printf("reply to %d may not have arrived: %v", ev.Sender, err)
					continue
				}
				log.Printf("reply to %d: %v", ev.Sender, err)
			}
		case jimmoscar.EventDisconnected:
			log.Printf("disconnected: %s", ev.Reason)
		case jimmoscar.EventReconnecting:
			log.Printf("reconnecting in %d ms", ev.DelayMs)
		}
	}
}

func env(key, fallback string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return fallback
}
