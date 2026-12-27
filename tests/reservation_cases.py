"""Reservation fixtures shared by the Rust and Coq source checkers."""
from scalar_cases import Case


PREFIX = (
    b"type RoomId is int;type UserId is int;"
    b"type GuestName is string[len:1..40,pattern:/[A-Za-z][A-Za-z ]*/];"
    b"type Minute is int[0..1440];"
    b"type Reservation is struct{room:RoomId;user:UserId;guest:GuestName;"
    b"start:Minute;end:Minute;}where{value.start<value.end};"
)
VALID = PREFIX + (
    b"fn main(){let reservation:Reservation={room:RoomId(101),user:UserId(7),"
    b"guest:\"Saku\",start:540,end:600};}"
)
REVERSED = PREFIX + (
    b"fn main(){let reservation:Reservation={room:RoomId(101),user:UserId(7),"
    b"guest:\"Saku\",start:600,end:540};}"
)
INVALID_NAME = PREFIX + b"fn main(){let guest:GuestName=\"\";}"
SWAPPED_IDS = PREFIX + b"fn main(){let room:RoomId=UserId(7);}"


SHARED = (
    Case(
        "reservation-valid",
        "Reservation qualification",
        VALID,
        "accept",
    ),
    Case(
        "reservation-reversed",
        "Reservation qualification",
        REVERSED,
        "reject",
        ((6, "ConstraintViolation", 266, 277),),
    ),
    Case(
        "reservation-name",
        "Reservation qualification",
        INVALID_NAME,
        "reject",
        ((6, "ConstraintViolation", 266, 271),),
    ),
    Case(
        "reservation-swapped-ids",
        "Reservation qualification",
        SWAPPED_IDS,
        "reject",
        ((5, "WrongType", 266, 270),),
    ),
)
