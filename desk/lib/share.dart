// Passing rooms on: as text that you send to someone who brings their own fish.
//
// Measured on 22 November 2026 in the first run with two fish in one room: both
// must enter the same room, two channel IDs, two user IDs, who has which table.
// Since 22 November 2026 the same holds for rooms at Matrix; the door of each
// table is in the text. One transposed digit, and nothing fits together,
// without anything saying so. Nemesus on this (translated from German): "Yes,
// build it."
//
// What is passed on is what both must enter the same way: the tables with their
// channels and languages, who they belong to, and what is entered about these
// people. What is not passed on is what belongs to each fish itself: who the
// host is, who is invited, the AI service, the model, the limits, the call
// names. Keys and tokens are not in the profile anyway.
//
// The text is readable, so that you see what you hand over. The form of the
// rooms and people in it is the same in which the program outputs a profile.
//
// Named limits:
// - The names the host has given people go along. Whoever passes on a room also
//   passes on these labels.
// - Whether the text is right is decided only by the program on saving, as with
//   every profile. Here only what is written is read.
// - If the text goes through a program that prettifies quotation marks, it is
//   no longer readable afterwards.

import 'dart:convert';

import 'model.dart';

const _marker = 'rusty_fish_rooms';

/// How many earlier messages the AI sees when nothing else is chosen. That adds
/// to the cost of every translation and therefore belongs to each fish itself;
/// it is not passed on.
const _defaultContextLines = 10;

/// What someone has passed on: the rooms and the people at their tables.
class SharedRooms {
  const SharedRooms({required this.rooms, required this.people});

  final List<Room> rooms;
  final List<Person> people;
}

/// The text you give to someone who brings their own fish.
String shareRoomsText(ProfileDoc doc) {
  final json = {
    _marker: 1,
    'rooms': [
      for (final room in doc.rooms)
        {
          'pass_through': room.passThrough,
          // Whether a table is served, each fish decides for itself.
          'seats': [for (final seat in room.seats) seat.toJson()],
        },
    ],
    'people': [
      for (final person in doc.people)
        // Whom the host has invited is their business and does not go along.
        Person(
          id: person.id,
          matrix: person.matrix,
          name: person.name,
          gender: person.gender,
          // How someone is addressed belongs to the room like their form.
          formality: person.formality,
          lang: person.lang,
          neutral: person.neutral,
        ).toJson(),
    ],
  };
  return const JsonEncoder.withIndent('  ').convert(json);
}

/// Reads a passed-on text. `null` if it is not one.
///
/// Copied from a chat, there is sometimes something before or after it, for
/// example a greeting or the three characters of a code block. So reading goes
/// from the first to the last curly brace.
SharedRooms? readSharedRooms(String text) {
  final start = text.indexOf('{');
  final end = text.lastIndexOf('}');
  if (start < 0 || end <= start) {
    return null;
  }
  final Object? json;
  try {
    json = jsonDecode(text.substring(start, end + 1));
  } on FormatException {
    return null;
  }
  if (json is! Map || json[_marker] != 1) {
    return null;
  }
  final rawRooms = json['rooms'];
  if (rawRooms is! List || rawRooms.isEmpty) {
    return null;
  }
  final rooms = <Room>[];
  for (final raw in rawRooms) {
    if (raw is! Map) {
      return null;
    }
    final room = Room.fromJson(raw.map((key, value) => MapEntry('$key', value)));
    // Fewer than two tables make no conversation.
    if (room.seats.length < 2) {
      return null;
    }
    rooms.add(
      Room(
        passThrough: room.passThrough,
        contextLines: _defaultContextLines,
        seats: [
          for (final seat in room.seats)
            Seat(
              door: seat.door,
              channel: seat.channel,
              lang: seat.lang,
              gender: seat.gender,
              owner: seat.owner,
            ),
        ],
      ),
    );
  }
  final rawPeople = json['people'];
  final people = <Person>[
    if (rawPeople is List)
      for (final raw in rawPeople)
        if (raw is Map)
          _uninvited(Person.fromJson(raw.map((key, value) => MapEntry('$key', value)))),
  ];
  return SharedRooms(rooms: rooms, people: people);
}

/// Who the person pasting can be: what the new profile points to them as host
/// with. These are the people named who have an ID, plus every ID that owns a
/// table without a person being entered for it.
///
/// The second is the case of a host who is in the profile only with their ID
/// and who owns the tables themselves. Measured on 25 November 2026 in Linux
/// Mint with a profile at the Matrix door: the selection offered nobody,
/// although both tables in the text carried the same ID. Nemesus typed his ID
/// by hand, and it matched neither of his two accounts. The profile ran anyway:
/// the fish treated both accounts as guests and asked both for consent
/// (20:41:12 and 20:41:59), and nothing said that the host was not recognised.
/// Nemesus on this (translated from German): "Yes, fix it."
///
/// Whether such an ID is right is decided, as with everything here, only by the
/// program on saving.
List<String> hostCandidates(SharedRooms shared) {
  final refs = <String>[
    for (final person in shared.people)
      if (person.id.isNotEmpty || person.matrix.isNotEmpty) person.ref,
  ];
  for (final room in shared.rooms) {
    for (final seat in room.seats) {
      final owner = seat.owner;
      if (owner == null || owner.isEmpty || refs.contains(owner)) {
        continue;
      }
      // If the table belongs to a person named, that person is already listed,
      // or they have no ID yet and so cannot be a host.
      if (shared.people.any((person) => person.answersTo(owner))) {
        continue;
      }
      refs.add(owner);
    }
  }
  return refs;
}

/// The same person, but not invited: whom a fish invites is decided by its
/// host, not by someone else's text.
Person _uninvited(Person person) => Person(
  id: person.id,
  matrix: person.matrix,
  name: person.name,
  gender: person.gender,
  formality: person.formality,
  lang: person.lang,
  neutral: person.neutral,
);
