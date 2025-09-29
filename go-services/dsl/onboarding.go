// Package dsl provides functions for onboarding and offboarding.
package dsl

// Onboard returns true if the value is greater than 0.
func Onboard(value int) bool {
	return value > 0
}

// Offboard returns true if the value is less than 0.
func Offboard(value int) bool {
	return value < 0
}

// AssembleCBU returns true if the value is equal to 0.
func AssembleCBU(value int) bool {
	return value == 0
}

// AssembleProductSet returns true if the value is equal to 0.
func AssembleProductSet(value int) bool {
	return value == 0
}

// GetResources returns true if the value is equal to 0.
// Using CBU and ProductSet looks up the internal servicing resources.
// and the LOB / App owners.   It uses this to calculate the data needed to activate the resources.
func GetServicingResources(value int) bool {
	return value == 0
}
