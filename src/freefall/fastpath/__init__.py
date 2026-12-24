"""Fast path: known controls found by picture, unknown ones by a small local
model, hard ones by a large local model. Off unless `pointer = "fast"`.

    match.py    find one recorded picture of a control in a frame, or refuse
    book.py     the reviewed file of known controls
    pointer.py  the `point "Click the Save button"` lane built on both

Every click it makes is a plain command line that goes through the brain's
safety gate, confirmation, window and stop checks like any other line.
"""
