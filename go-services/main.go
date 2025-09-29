package main

import (
	"fmt"
	"go-services/dsl"
)

func main() {
	fmt.Println("Test harness to DSL")
	result := dsl.Onboard(5)
	fmt.Printf("Onboard result: %t\n", result)

	result = dsl.Offboard(-5)
	fmt.Printf("Offboard result: %t\n", result)
	
	result = dsl.AssembleCBU(1)
	result = dsl.AssembleCBU(2)
	result = dsl.AssembleProductSet(2)
	result = dsl.GetServicingResources(4)
}
