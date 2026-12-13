package main

import (
	"fmt"
	"os"
	"path/filepath"
)

func main() {
	home := os.Getenv("USERPROFILE")
	fmt.Println("Hello from Go")
	fmt.Println("config:", filepath.Join(home, "config.ini"))
}
