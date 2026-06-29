package examples

import "fmt"

// ProcessItems doubles each positive integer in a slice.
func ProcessItems(items []int) []int {
	result := make([]int, 0)
	for _, item := range items {
		if item > 0 {
			result = append(result, item*2)
		}
	}
	return result
}

// HandleItems is structurally identical to ProcessItems and should be flagged
// as a duplicate by similarity-go.
func HandleItems(data []int) []int {
	output := make([]int, 0)
	for _, d := range data {
		if d > 0 {
			output = append(output, d*2)
		}
	}
	return output
}

// FormatGreeting is unrelated and should not be flagged.
func FormatGreeting(name string) string {
	return fmt.Sprintf("hello, %s", name)
}
