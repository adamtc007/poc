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
	fmt.Printf("AssembleCBU result: %t\n", result)
	result = dsl.AssembleCBU(2)
	fmt.Printf("AssembleCBU result: %t\n", result)
	result = dsl.AssembleProductSet(2)
	fmt.Printf("AssembleProductSet result: %t\n", result)
	result = dsl.GetServicingResources(4)
	fmt.Printf("GetServicingResources result: %t\n", result)
}
