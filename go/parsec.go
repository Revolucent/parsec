package parsec

type Output[I, O any] struct {
	Input  I
	Output O
}

func (o Output[I, O]) Transform[N any](f func(O) N) Output[I, N] {
	return Output[I, N]{Input: o.Input, Output: f(o.Output)}
}

type ParseErrorReason uint

const (
	NoMatch ParseErrorReason = iota
	EOF
)

type ParseError[I any] struct {
	Reason    ParseErrorReason
	Start     I
	Length    int
	Committed bool
}

func (e *ParseError[I]) Error() string {
	return "error"
}

type Parser[I, O any] interface {
	Parse(input I) (*Output[I, O], *ParseError[I])
}

type ParseImpl[I, O any] struct{}

func (p ParseImpl[I, O]) Parse(input I) (*Output[I, O], *ParseError[I])

func (p ParseImpl[I, O]) Many() ManyImpl[I, O] {
	var impl ParseImpl[I, []O]
	return ManyImpl[I, O]{ParseImpl: impl, parser: p}
}

type ManyImpl[I, O any] struct {
	ParseImpl[I, []O]
	parser Parser[I, O]
}

func (m ManyImpl[I, O]) Parse(input I) (*Output[I, []O], *ParseError[I]) {
	var outputs []O
	for {
		output, err := m.parser.Parse(input)
		if err != nil {
			if err.Committed {
				return nil, err
			} else {
				break
			}
		}
		outputs = append(outputs, output.Output)
		input = output.Input
	}
	return &Output[I, []O]{Input: input, Output: outputs}, nil
}
