//go:build !cgo

package jimmoscar

// The package loads a native library through cgo. Without cgo this line
// stops the build with the message below.
var _ int = "jimmoscar needs cgo: build with CGO_ENABLED=1 and a C compiler"
