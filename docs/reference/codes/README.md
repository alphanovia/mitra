# Codes

Every error and finding Mitra gives has a page here: what it means, an
example, and the fix. The letter says which step found it.

## P (parse): the text of the model

- [P001](P001.md): a character that starts nothing
- [P002](P002.md): a string that is not closed
- [P003](P003.md): not what the language has here
- [P004](P004.md): a tuple or record whose type cannot be told
- [P005](P005.md): a fraction with zero below
- [P006](P006.md): a `match` that misses a case, or has an arm never taken
- [P007](P007.md): an unknown variant, one without its enum, or a wrong count of values
- [P008](P008.md): a type given the wrong type arguments
- [P009](P009.md): a value whose type cannot be told here
- [P010](P010.md): a part no file of the project declares
- [P011](P011.md): a text nested past the parser's depth budget
- [P012](P012.md): a part reopened as another kind
- [P013](P013.md): a method call on a value whose part has no such method
- [P014](P014.md): a part a `use` names that two folders declare
- [P015](P015.md): a `mitra.toml` Mitra cannot read
- [P016](P016.md): a value `;` drops that is not `()`
- [P017](P017.md): a name alone names a part at two levels
- [P018](P018.md): a route binding a name it reads nowhere
- [P019](P019.md): a call giving a function more or fewer types than it has type parameters
- [P020](P020.md): a type a type parameter's bound refuses
- [P021](P021.md): an associated type the call gives other than the impl names
- [P022](P022.md): functions compared with `==`
- [P023](P023.md): a function used other than called or passed on
- [P024](P024.md): a call of an input that is no function
- [P025](P025.md): `all` outside a claim
- [P026](P026.md): a tie written in the model
- [P027](P027.md): an `evals` block that cannot be read
- [P028](P028.md): a context a test names that its block does not give
- [P029](P029.md): a char literal that is not one grapheme

## M (model): names, types and structure (`check`, before agree)

- [M001](M001.md): a name is not a word
- [M002](M002.md): a name is declared twice
- [M003](M003.md): a type that no record declares
- [M004](M004.md): a record made other than as declared
- [M005](M005.md): a body not of the type its function gives
- [M006](M006.md): a claim that is not a truth
- [M007](M007.md): a name that names no proposition
- [M008](M008.md): a proposition of another part
- [M009](M009.md): a require from no ensure of another part
- [M010](M010.md): a tie to no part, record or function
- [M011](M011.md): an empty list of an ensure
- [M012](M012.md): a proof that does not show its rule
- [M013](M013.md): a declaration that rests on itself
- [M014](M014.md): a rule named through itself
- [M015](M015.md): a row not of its function's types
- [M016](M016.md): a use that names nothing of another part, or a name twice
- [M017](M017.md): a call of no function
- [M018](M018.md): a function or record of another part, not used
- [M019](M019.md): a function that calls itself, not on a part of its input
- [M020](M020.md): an impl that does not fit its contract, or names no function
- [M021](M021.md): a model example that names no input or output, or states no output
- [M022](M022.md): a given or a call of a row not of its function's types
- [M023](M023.md): a correct, all or any a rule cannot write
- [M024](M024.md): two facts at one point that differ
- [M025](M025.md): a range type that holds no number
- [M026](M026.md): a row outside the range of its type
- [M027](M027.md): an enum or a record declared so that no value fits it
- [M028](M028.md): a part holding parts that holds more than parts, requires, ensures and evals
- [M029](M029.md): an ensure of a part holding parts that rests on what is not its parts' ensures
- [M030](M030.md): a `self` that is not the first of a method of a part with a record
- [M031](M031.md): a claim `by induction` on what is not an input that is a tree
- [M032](M032.md): a proof written as its step alone that no proof, or two, fill in
- [M033](M033.md): a claim `by invariant` of what is not a loop's function
- [M034](M034.md): a set of a rule whose range holds no point
- [M035](M035.md): a route claim of a function with no body
- [M036](M036.md): a route naming no function of the model
- [M037](M037.md): an impl of a contract without one of the contracts it extends
- [M038](M038.md): a named value `#a` of a type whose values are written, or of two types
- [M039](M039.md): a step whose shape or start does not fit
- [M040](M040.md): an evals block plays a part that is no environment
- [M041](M041.md): a `main` that is not a program's entry: its shape, its part or its body
- [M042](M042.md): two `main`s that would be programs of one name
- [M043](M043.md): a promise that rests on nothing
- [M044](M044.md): a function the model says nothing of

## A (agree): the model compared with itself (`check`)

- [A001](A001.md): a body that breaks a claim
- [A002](A002.md): a body that disagrees with a row
- [A003](A003.md): a row that breaks a claim
- [A004](A004.md): claims no value keeps together
- [A005](A005.md): a contract claim a function that fits breaks
- [A006](A006.md): an example of the model the model does not give
- [A007](A007.md): a comparison not decided
- [A008](A008.md): two examples at one point that differ
- [A009](A009.md): an input of a model example no output reads
- [A010](A010.md): a comparison that holds given the claims of a function with no body
- [A011](A011.md): a call a row's `then` lists that the run does not make
- [A012](A012.md): a value written in a row that breaks its record's claims
- [A013](A013.md): a loop that never ends
- [A014](A014.md): a row whose run calls for a value nothing gives
- [A015](A015.md): a given a row's run never calls
- [A016](A016.md): a row whose run reaches a budget
- [A017](A017.md): a row the claims of a function with no body refuse
- [A018](A018.md): a given that breaks a claim of its function
- [A019](A019.md): an enum case no body makes
- [A020](A020.md): a failure a body turns into an ordinary value
- [A021](A021.md): an input a body never reads
- [A022](A022.md): a route counting a function the run never calls
- [A023](A023.md): a route of a row the run breaks
- [A024](A024.md): a claim a symbolic run breaks
- [A025](A025.md): a condition on opaque results a claim needs, and no claim states
- [A026](A026.md): two givens with `_` match one call and give two values
- [A027](A027.md): a `given` its function's partial body cannot give
- [A028](A028.md): a `use` that changes nothing
- [A029](A029.md): an `as` bounds do not show fits
- [A030](A030.md): a body with no value at some inputs, no claim reading it
- [A031](A031.md): a test row the claims leave to the system
- [A032](A032.md): claims of several functions no result keeps together

## R (reader): `mitra:` comments in code and the test report

- [R001](R001.md): a `mitra:` comment the reader cannot read
- [R002](R002.md): a tie comment on no item, or to nothing of the model
- [R003](R003.md): a `measures` comment on no test
- [R004](R004.md): a test that measures nothing the reader knows
- [R005](R005.md): a measuring test that did not run
- [R006](R006.md): what names nothing of the model, or is not of its types
- [R007](R007.md): a measurement through no tie
- [R008](R008.md): a review seeing a test that did not pass
- [R009](R009.md): a test binary that stopped before its result
- [R010](R010.md): a test Mitra could not read in the report
- [R011](R011.md): a field or variant on one side of a tie only
- [R012](R012.md): a field whose Rust type holds values its model type does not
- [R013](R013.md): a Rust form Mitra cannot write yet
- [R014](R014.md): a given no row follows
- [R015](R015.md): a tie to nothing
- [R016](R016.md): a call the world answered twice, differently
- [R017](R017.md): a checker that said nothing of its tie
- [R018](R018.md): a review of what the model no longer says
- [R019](R019.md): a call a test recorded with a value it cannot write
- [R020](R020.md): a failed test the model does not explain
- [R021](R021.md): compiled code, or a proof of it, that changed since
- [README](README.md): # Codes

## V (evidence): measurements and reviews

- [V001](V001.md): a measurement that names no input or output
- [V002](V002.md): a measurement through no tie
- [V003](V003.md): a measured value not of its type, or of an opaque record
- [V004](V004.md): a measurement of no run
- [V005](V005.md): a review of nothing a review can name
- [V006](V006.md): a measurement missing an input, or with no output
- [V007](V007.md): a voice missing, not of a kind, Mitra's own, or saying twice
- [V008](V008.md): a measured value outside the range of its type
- [V009](V009.md): a checker's verdict on what is no ensure

## X (explain): the model against the evidence

- [X001](X001.md): a measurement nothing in the model says what to expect of
- [X002](X002.md): a failed test whose expected value the model does not give
- [X003](X003.md): a claim a measurement does not decide
- [X004](X004.md): an output the model cannot compute from the inputs
- [X005](X005.md): an input nothing measured reads
- [X006](X006.md): judging stopped before it was done
- [X007](X007.md): an opaque function measured the same each time
- [X008](X008.md): two measurements that say one thing, by one voice and count
- [X009](X009.md): a budget of steps or depth reached
- [X010](X010.md): a value known in part, where only what is not known could tell
- [X011](X011.md): a measured value outside the range of its type
- [X012](X012.md): a link, or what a checker says, no voice reviewed
- [X013](X013.md): an all or an any over a set no point is in
- [X014](X014.md): a measured value that breaks, or may break, its record's claims
- [X015](X015.md): a run that says an ensure fails
- [X016](X016.md): a measured point at which a loop never ends
- [X017](X017.md): a case the model holds its claims on that no measured run took
- [X018](X018.md): a case the model breaks: a test to keep once the model is fixed
- [X019](X019.md): a promise the model needs that nothing makes: claim it, test it
- [X020](X020.md): an invariant of the model: a property to test over the code
- [X021](X021.md): a test of an evals block never run on the system
- [X022](X022.md): an `as` no bound shows fits: a bound to write, a test past it
- [X023](X023.md): a promise that is not strong: what would make it stronger
- [X024](X024.md): a measurement the claims of a function it goes through leave open

## B (blame): diagnoses

- [B001](B001.md): a conflict the model's claims alone hold
- [B002](B002.md): more diagnoses than blame looked for
- [B003](B003.md): a diagnosis a proof by cases may outlive

## G (generate): what `mitra generate` refuses to make code of

- [G001](G001.md): a body to compile that holds a form that only judges
- [G002](G002.md): a function to generate that nothing says what it gives
- [G003](G003.md): a body to compile that breaks its claim
- [G004](G004.md): a form the Rust emitter does not write yet
- [G005](G005.md): a function tied to a program's code, which no other program can call
- [G006](G006.md): the crate written does not build where no agent writes
- [G007](G007.md): your code linked to a function breaks the function's fact, claim or body
- [G008](G008.md): the code written fails a test of an evals block, on the world the block plays
- [G009](G009.md): your code linked to a function takes or gives other than the model's function
- [G010](G010.md): a record of the model tied to a trait of your code
- [G011](G011.md): a record of the model tied to a struct whose fields your code keeps private
- [G012](G012.md): a check of the toolchain fails on code Mitra wrote
- [G013](G013.md): a derive asked of every type written names a crate mitra.toml does not allow
- [G014](G014.md): an attribute of mitra.toml names no type or field the crate writes
- [G015](G015.md): the Rust compiled from a body breaks a fact or a claim the body keeps
- [G016](G016.md): Verus does not prove a claim on the Rust written
- [G017](G017.md): the prover `[generate] prove` asks for did not run
