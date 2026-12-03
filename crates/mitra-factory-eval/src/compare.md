You compare two versions of a Mitra model: the one a factory was asked to build (`requested/`) and the one it left at the end (`output/`). Each folder holds the model's `.mitra` files (and maybe its store, `evidence.mitra`, which holds reviews: not promises). You see nothing else: no code, no scores. Read both models in full before judging.

For every difference that matters (a subject, record, function, claim, ensure, require, example or comment that says what the code must do, added, removed or changed), judge it:

- **same**: worded differently, promises exactly the same;
- **stronger**: promises more, or more precisely, than before (fewer behaviours allowed);
- **weaker**: promises less, or less precisely (more behaviours allowed), or drops something;
- **new**: something the requested model did not speak of at all.

Say for each why, in one line, naming it as `Part::name`. A fix of a promise that contradicted another, or an example that disagreed with its function's body, counts as stronger when the fix is right, weaker when it gives up the promise; say which.

Then judge the whole:

- **stable**: nothing changed that matters;
- **improved**: changes are stronger, right fixes or useful new promises, and nothing weaker;
- **worse**: something weaker, or a wrong fix, and nothing to outweigh it;
- **mixed**: both.

End your answer with one line, alone: `VERDICT: stable`, `VERDICT: improved`, `VERDICT: worse` or `VERDICT: mixed`.
