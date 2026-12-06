// What someone gives an AI to find a fault in a profile: the status of the
// profile and its log, as text for the clipboard.
//
// Nemesus on 23 November 2026 (translated from German), after the first real
// run of a mixed room: "a really cool help would be a button where you can put
// the current text of bridge, probe etc. into the clipboard, to share it with
// AI." And asked what it should include: "two buttons. With and without. So
// that the SysOp has the choice of what he shares with AI."
//
// Without: the status, the rooms by door and language, where the AI sends, and
// the log. No people: neither the names the host gives them, nor their IDs, nor
// the host. Until then the rule was that these names never leave the profile;
// that remains the default.
//
// With: in addition the whole profile, the way the window sends it to the
// program.
//
// Never included: a key, a token, the text of a message. The program writes
// only IDs and reasons into its log.

import 'dart:convert';

import 'model.dart';

/// The ID of a person at Matrix, as it can appear in a line of the log, for
/// example with a message that could not be decrypted. A punctuation mark after
/// the ID is not part of it.
final _matrixUser = RegExp(r'@[^\s:@]+:[^\s,;)]*[^\s,;):.]');

/// The text for the clipboard.
///
/// - `status`: what the card calls the status, for example "Running".
/// - `service`: the AI service, as the card calls it, if it knows it.
/// - `log`: the lines of the log on the card.
/// - `runError`: why the profile is not running in this run, if it is not.
/// - `withPeople`: with the whole profile, so with the people too.
String reportForAi({
  required ProfileEntry entry,
  required String status,
  required List<String> log,
  required bool withPeople,
  String? service,
  String? runError,
}) {
  final out = StringBuffer()
    ..writeln('Rusty Fish: profile "${entry.name}", copied to find a fault.')
    ..writeln(
      withPeople
          ? 'With the full profile: it holds the names the host gives people and their '
                'user ids.'
          : 'Left out: the people of this profile, their user ids and the host.',
    )
    ..writeln('Never in here: a key, a token, the text of a message.')
    ..writeln()
    ..writeln('Status: $status');
  final doc = entry.doc;
  if (doc == null) {
    out.writeln('The program refuses this profile: ${entry.error ?? 'it gave no reason'}');
  } else {
    out.writeln('Rooms:');
    for (final (index, room) in doc.rooms.indexed) {
      final seats = [
        for (final seat in room.seats)
          '${doorLabel(seat.door)}, ${doc.languageAt(seat)}${seat.served ? '' : ' (read only)'}',
      ];
      final neutral = room.passThrough.isEmpty ? 'none' : room.passThrough.join(', ');
      out.writeln('- Room ${index + 1}: ${seats.join(' ⇄ ')} · neutral: $neutral');
      out.writeln('  ${connectionText(room)}');
    }
    out.writeln('AI: ${service ?? doc.provider} · ${doc.model}');
    if (entry.ai case final ai?) {
      if (aiPlaceText(ai) case final where?) {
        out.writeln(where);
      }
    }
    out.writeln(
      doc.aiNames.isEmpty ? 'Translator only.' : 'The AI answers to: ${doc.aiNames.join(', ')}',
    );
  }
  if (runError != null) {
    out.writeln('Why it is not running: $runError');
  }
  out
    ..writeln()
    ..writeln(
      log.isEmpty
          ? 'Log: empty. The fish has said nothing about this profile since the window opened.'
          : 'Log (${log.length} ${log.length == 1 ? 'line' : 'lines'}; the fish writes ids and '
                'reasons, never the text of a message):',
    );
  for (final line in log) {
    // Without people also means: without their IDs in the log.
    out.writeln(withPeople ? line : line.replaceAll(_matrixUser, '@…'));
  }
  if (withPeople && doc != null) {
    out
      ..writeln()
      ..writeln('The profile, as the window sends it to the program:')
      ..writeln(const JsonEncoder.withIndent('  ').convert(doc.toJson()));
  }
  return out.toString();
}
