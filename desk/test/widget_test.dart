// Tests of the window against the fake. Written first, failed against an
// empty skeleton, then the window built to match.

import 'package:flutter/services.dart' show SystemChannels;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:rusty_fish_desk/cli.dart';
import 'package:rusty_fish_desk/log_file.dart';
import 'package:rusty_fish_desk/main.dart';
import 'package:rusty_fish_desk/model.dart';
import 'package:rusty_fish_desk/share.dart';

import 'fake_cli.dart';

const today = '2026-11-20';

Future<void> open(
  WidgetTester tester,
  FakeCli fake, {
  OpenLog Function(String profilesDir, String profile)? openLog,
}) async {
  // A window the size of an ordinary desktop, so that the cards stand next
  // to each other as in the real program.
  tester.view.physicalSize = const Size(1500, 1000);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    DeskApp(
      cli: fake,
      refreshEvery: null,
      today: () => today,
      now: () => DateTime(2026, 11, 21, 3, 2, 52),
      openLog: openLog,
    ),
  );
  await tester.pumpAndSettle();
}

/// Switches the fish on. The fake then says for every profile named that the
/// fish serves it, as the real program does.
Future<void> switchOn(
  WidgetTester tester,
  FakeCli fake, {
  List<String> serving = const [],
}) async {
  await tester.tap(find.byKey(const ValueKey('fish-switch')));
  await tester.pumpAndSettle();
  for (final name in serving) {
    fake.lastRun!.emit('rusty-fish: [$name] serving');
  }
  await tester.pumpAndSettle();
}

/// The one switch of the fish.
ButtonStyleButton fishSwitch(WidgetTester tester) =>
    tester.widget<ButtonStyleButton>(find.byKey(const ValueKey('fish-switch')));

Finder inCard(String profile, Finder what) {
  return find.descendant(
    of: find.byKey(ValueKey('profile-$profile')),
    matching: what,
  );
}

String textOf(WidgetTester tester, Key key) {
  final field = find.descendant(
    of: find.byKey(key),
    matching: find.byType(EditableText),
  );
  return tester.widget<EditableText>(field).controller.text;
}

FakeCli threeProfiles() {
  return FakeCli(
    entries: [
      entryOf(
        docOf(
          'tea',
          aiNames: ['Fish', 'Фиш'],
          people: const [
            Person(id: '100', gender: Gender.male),
            Person(id: '200', gender: Gender.female),
          ],
        ),
        usage: const Usage(
          day: today,
          translationTokens: 3231,
          allowedToday: 100000,
        ),
        running: true,
      ),
      entryOf(
        docOf('study'),
        usage: const Usage(
          day: '2026-11-18',
          translationTokens: 999,
          allowedToday: 100000,
        ),
      ),
      brokenEntry('old', 'configuration: `lang` is empty for channel 222'),
    ],
  );
}

void main() {
  startRequests();

  testWidgets('the overview shows a valid, a running and a broken profile', (
    tester,
  ) async {
    await open(tester, threeProfiles());

    expect(inCard('tea', find.text('tea')), findsOneWidget);
    expect(inCard('tea', find.text('German ⇄ Russian')), findsOneWidget);
    // Which service translates with which model is on the card.
    expect(inCard('tea', find.text('ChatGPT (OpenAI) · some-model')), findsOneWidget);
    expect(inCard('tea', find.textContaining('111')), findsOneWidget);
    expect(inCard('tea', find.textContaining('222')), findsOneWidget);
    expect(inCard('tea', find.text('2 people listed')), findsOneWidget);
    expect(inCard('tea', find.text('AI answers to Fish, Фиш')), findsOneWidget);
    // Nemesus on 20 November 2026: the overview did not show which language
    // stays untranslated.
    expect(inCard('tea', find.text('English stays untranslated')), findsOneWidget);
    expect(
      inCard('tea', find.text('3,231 of 100,000 tokens today')),
      findsOneWidget,
    );
    // This profile is running but was not started by this window.
    expect(inCard('tea', find.text('Running')), findsOneWidget);
    expect(inCard('tea', find.textContaining('outside this window')), findsOneWidget);

    expect(inCard('study', find.text('Stopped')), findsOneWidget);
    expect(inCard('study', find.text('translator only')), findsOneWidget);
    expect(inCard('study', find.text('no people listed')), findsOneWidget);
    // The stored usage is from an earlier day.
    expect(inCard('study', find.text('not used today')), findsOneWidget);
    // No card has a switch of its own. And as long as a fish is running from
    // outside, none can be switched on here.
    expect(inCard('study', find.text('Start')), findsNothing);
    expect(fishSwitch(tester).onPressed, isNull);

    expect(inCard('old', find.text('Invalid')), findsOneWidget);
    expect(
      inCard('old', find.textContaining('`lang` is empty for channel 222')),
      findsOneWidget,
    );
    // A broken profile can neither be started nor opened in the window.
    expect(inCard('old', find.text('Start')), findsNothing);
    expect(inCard('old', find.text('Edit')), findsNothing);
    expect(inCard('old', find.text('Delete')), findsOneWidget);

    expect(find.text('The fish runs while this window is open and this PC is awake.'), findsOneWidget);
    expect(find.textContaining(r'C:\fish\profiles'), findsWidgets);
  });

  testWidgets('the title bar says only whether the secrets are stored', (
    tester,
  ) async {
    await open(tester, threeProfiles());
    // Four services need a key, one of them is stored. The own model does not
    // count, because it needs none.
    expect(find.text('AI keys: 1 of 4 stored'), findsOneWidget);
    expect(find.text('Discord: not stored'), findsOneWidget);
  });

  group('the guide for an AI', () {
    /// Intercepts what the window puts on the clipboard.
    List<String> clipboardOf(WidgetTester tester) {
      final copied = <String>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            copied.add('${(call.arguments as Map)['text']}');
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );
      return copied;
    }

    FakeCli withBot({required bool stored}) => FakeCli(
      entries: [entryOf(docOf('study'))],
      keys: KeyStatus({'openai': true, 'discord': stored}),
    );

    testWidgets('one click copies the link that brings the own bot onto a server', (tester) async {
      final copied = clipboardOf(tester);
      await open(tester, withBot(stored: true));
      await tester.tap(find.byKey(const ValueKey('chip-bot-token')));
      await tester.pumpAndSettle();

      await tester.tap(find.byKey(const ValueKey('copy-invite')));
      await tester.pumpAndSettle();
      expect(copied, [
        'https://discord.com/oauth2/authorize?client_id=42&scope=bot&permissions=536939520',
      ]);
      // What to do with the link is said right next to it.
      expect(find.textContaining('Send it to whoever owns the server'), findsOneWidget);
    });

    testWidgets('without a stored bot token there is no link to copy', (tester) async {
      await open(tester, withBot(stored: false));
      await tester.tap(find.byKey(const ValueKey('chip-bot-token')));
      await tester.pumpAndSettle();
      expect(find.byKey(const ValueKey('secret-row-discord')), findsOneWidget);
      expect(find.byKey(const ValueKey('copy-invite')), findsNothing);
    });

    testWidgets('a program that cannot make the link says why and copies nothing', (tester) async {
      final copied = clipboardOf(tester);
      final fake = withBot(stored: true)
        ..inviteError = 'cannot read the id of the bot from the stored token';
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('chip-bot-token')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('copy-invite')));
      await tester.pumpAndSettle();
      expect(copied, isEmpty);
      expect(
        find.text('Cannot make the link: cannot read the id of the bot from the stored token'),
        findsOneWidget,
      );
    });

    testWidgets('the About window says what the fish is for, who made it and where to find them', (
      tester,
    ) async {
      final copied = clipboardOf(tester);
      await open(tester, threeProfiles());
      expect(find.text('Who made it'), findsNothing);

      await tester.tap(find.byKey(const ValueKey('about')));
      await tester.pumpAndSettle();
      expect(find.text('Version 0.4.6'), findsOneWidget);
      expect(find.textContaining('each in their own language'), findsOneWidget);
      // Both doors, and not only one's own PC.
      expect(find.textContaining('in a Discord channel or a Matrix room'), findsOneWidget);
      expect(find.textContaining('on your own PC or server'), findsOneWidget);
      expect(find.text('Nemesus (Christian Ermisch)'), findsOneWidget);
      // Who he is, in his own words.
      expect(find.textContaining('meaningful connections between people'), findsOneWidget);
      expect(find.text('christianermisch.com'), findsOneWidget);
      // Where the source code is, and under which license the fish stands.
      expect(find.text('github.com/Nemesus314/rusty-fish'), findsOneWidget);
      expect(find.textContaining('GNU Affero General Public License'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('copy-website')));
      await tester.pumpAndSettle();
      expect(copied, ['christianermisch.com']);

      await tester.tap(find.text('Close'));
      await tester.pumpAndSettle();
      expect(find.text('Who made it'), findsNothing);
    });

    testWidgets('one click puts the program\'s own description on the clipboard', (
      tester,
    ) async {
      final copied = clipboardOf(tester);
      await open(tester, threeProfiles());
      await tester.tap(find.byKey(const ValueKey('copy-guide')));
      await tester.pumpAndSettle();
      expect(copied, ['# Rusty Fish: what it is\n']);
      expect(find.textContaining('Guide copied.'), findsOneWidget);
    });

    testWidgets('a program without a guide says so and copies nothing', (
      tester,
    ) async {
      final copied = clipboardOf(tester);
      final fake = threeProfiles()..guideError = 'unrecognized subcommand \'guide\'';
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('copy-guide')));
      await tester.pumpAndSettle();
      expect(copied, isEmpty);
      expect(
        find.text('Cannot copy the guide: unrecognized subcommand \'guide\''),
        findsOneWidget,
      );
    });
  });

  testWidgets('a refused save shows the reason and keeps what was typed', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const ValueKey('field-model')),
      'my-new-model',
    );
    fake.saveError = 'configuration: `model` is not known to the provider';
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(
      find.textContaining('`model` is not known to the provider'),
      findsOneWidget,
    );
    expect(find.text('Save'), findsOneWidget, reason: 'the form stays open');
    expect(textOf(tester, const ValueKey('field-model')), 'my-new-model');
    expect(fake.saved, isEmpty);

    // After the correction the same form goes through and closes.
    fake.saveError = null;
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved.single.model, 'my-new-model');
    expect(fake.saved.single.name, 'study');
    expect(find.text('Save'), findsNothing);
    expect(inCard('study', find.text('study')), findsOneWidget);
  });

  testWidgets('saving sends every part of the profile back unchanged', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    // The name of an existing profile is fixed.
    expect(textOf(tester, const ValueKey('field-name')), 'study');
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    final doc = fake.saved.single;
    expect(doc.toJson(), docOf('study').toJson());
  });

  testWidgets('a new profile starts with one room of two seats', (tester) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(find.text('New profile'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const ValueKey('field-name')), 'fresh');
    await tester.enterText(find.byKey(const ValueKey('field-model')), 'm');
    await tester.enterText(find.byKey(const ValueKey('field-host')), '42');
    await tester.enterText(find.byKey(const ValueKey('seat-0-0-channel')), '7');
    await tester.enterText(find.byKey(const ValueKey('seat-0-0-lang')), 'German');
    await tester.enterText(find.byKey(const ValueKey('seat-0-1-channel')), '8');
    await tester.enterText(find.byKey(const ValueKey('seat-0-1-lang')), 'Korean');
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    final doc = fake.saved.single;
    expect(doc.name, 'fresh');
    expect(doc.host, '42');
    expect(doc.aiNames, isEmpty);
    expect(doc.rooms.single.seats.map((s) => '${s.channel}:${s.lang}'), [
      '7:German',
      '8:Korean',
    ]);
    expect(doc.rooms.single.seats.every((s) => s.gender == null), isTrue);
    // Decided by Nemesus on 20 November 2026 (translated from German: "Yes,
    // prefill"): a new profile comes with English as its neutral language. It
    // stays a field that can be emptied.
    expect(doc.rooms.single.passThrough, ['English']);
    // A new profile starts at the service that existed before the choice.
    expect(doc.provider, 'openai');
  });

  testWidgets('a name the program would refuse is flagged while typing', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(find.text('New profile'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const ValueKey('field-name')), 'Tea Time');
    // Wait until the hint has fully replaced the help text.
    await tester.pumpAndSettle();
    expect(find.textContaining('Only a-z, 0-9'), findsOneWidget);
    expect(find.textContaining('are possible'), findsOneWidget);

    // A name that already exists would replace a profile.
    await tester.enterText(find.byKey(const ValueKey('field-name')), 'study');
    await tester.pumpAndSettle();
    expect(find.text('A profile named study already exists.'), findsOneWidget);
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved, isEmpty);
  });

  testWidgets('duplicating opens a copy under a new name', (tester) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Duplicate')));
    await tester.pumpAndSettle();
    expect(textOf(tester, const ValueKey('field-name')), 'study-copy');
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();

    expect(fake.saved.single.name, 'study-copy');
    expect(fake.saved.single.rooms.single.seats.length, 2);
    expect(inCard('study', find.text('study')), findsOneWidget);
    expect(inCard('study-copy', find.text('study-copy')), findsOneWidget);
  });

  testWidgets('deleting asks first and says where the profile goes', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Delete')));
    await tester.pumpAndSettle();
    expect(find.textContaining('trash'), findsWidgets);
    expect(fake.deleted, isEmpty);

    await tester.tap(find.text('Move to trash'));
    await tester.pumpAndSettle();
    expect(fake.deleted, ['study']);
    expect(find.byKey(const ValueKey('profile-study')), findsNothing);
  });

  testWidgets('a stored secret is nowhere in the window afterwards', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);
    const secret = 'tok-very-secret-123';

    // The indicator is named after the door, like "Matrix" next to it (Nemesus
    // on 23 November 2026); the window behind it says what is stored there.
    await tester.tap(find.text('Discord: not stored'));
    await tester.pumpAndSettle();
    expect(find.text('Discord bot token'), findsOneWidget);
    await tester.enterText(find.byKey(const ValueKey('secret-discord')), secret);
    await tester.tap(find.byKey(const ValueKey('store-discord')));
    await tester.pumpAndSettle();

    expect(fake.secrets['discord'], secret);
    expect(find.textContaining('very-secret'), findsNothing);
    for (final field in tester.widgetList<EditableText>(find.byType(EditableText))) {
      expect(field.controller.text, isNot(contains('very-secret')));
    }
    expect(find.text('Discord: stored'), findsOneWidget);
  });

  testWidgets('forgetting a secret asks first', (tester) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(find.text('AI keys: 1 of 4 stored'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('forget-openai')));
    await tester.pumpAndSettle();
    expect(fake.forgotten, isEmpty);
    expect(find.text('Forget the key for ChatGPT (OpenAI)?'), findsOneWidget);

    await tester.tap(find.text('Forget it'));
    await tester.pumpAndSettle();
    expect(fake.forgotten, ['openai']);
    expect(find.text('AI keys: 0 of 4 stored'), findsOneWidget);
  });

  testWidgets('the secrets list every service and never show a value', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);
    await tester.tap(find.byKey(const ValueKey('chip-ai-keys')));
    await tester.pumpAndSettle();

    Finder inDialog(Finder what) =>
        find.descendant(of: find.byType(AlertDialog), matching: what);
    Finder inRow(String entry, Finder what) => find.descendant(
      of: find.byKey(ValueKey('secret-row-$entry')),
      matching: what,
    );

    // Every indicator of the title bar opens its own part: here are the keys
    // of the services, not the bot's token and not the Matrix account.
    expect(find.byKey(const ValueKey('secret-row-discord')), findsNothing);
    expect(find.byKey(const ValueKey('secret-row-matrix')), findsNothing);
    for (final title in [
      'ChatGPT (OpenAI)',
      'Grok (xAI)',
      'Gemini (Google)',
      'Claude (Anthropic)',
      'Own model or other service',
    ]) {
      expect(inDialog(find.text(title)), findsOneWidget, reason: title);
    }
    expect(inRow('openai', find.text('stored')), findsOneWidget);
    expect(inRow('xai', find.text('not stored')), findsOneWidget);
    // An own model often needs no key. That is said next to it.
    expect(inRow('custom', find.textContaining('optional')), findsOneWidget);
    expect(inRow('xai', find.textContaining('optional')), findsNothing);

    const secret = 'xai-very-secret-456';
    await tester.ensureVisible(find.byKey(const ValueKey('store-xai')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const ValueKey('secret-xai')), secret);
    await tester.tap(find.byKey(const ValueKey('store-xai')));
    await tester.pumpAndSettle();

    expect(fake.secrets['xai'], secret);
    expect(find.textContaining('very-secret'), findsNothing);
    for (final field in tester.widgetList<EditableText>(find.byType(EditableText))) {
      expect(field.controller.text, isNot(contains('very-secret')));
    }
    expect(inRow('xai', find.text('stored')), findsOneWidget);
    expect(find.text('AI keys: 2 of 4 stored'), findsOneWidget);
  });

  testWidgets('the chosen AI service is saved with the profile', (tester) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    // Before a switch there is no hint about the model names.
    expect(find.textContaining('Model names differ'), findsNothing);

    await tester.tap(find.byKey(const ValueKey('field-provider')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Grok (xAI)').last);
    await tester.pumpAndSettle();
    // The model stays, but gets a hint: with the new service it has a
    // different name.
    expect(textOf(tester, const ValueKey('field-model')), 'some-model');
    expect(find.textContaining('Model names differ'), findsOneWidget);

    await tester.tap(find.text('Load models'));
    await tester.pumpAndSettle();
    expect(fake.modelRequests.single.provider, 'xai');
    await tester.tap(find.text('beta-model'));
    await tester.pumpAndSettle();
    // A model from the list of this service no longer needs the hint.
    expect(find.textContaining('Model names differ'), findsNothing);

    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved.single.provider, 'xai');
    expect(fake.saved.single.model, 'beta-model');
    expect(fake.saved.single.baseUrl, isNull);
    expect(inCard('study', find.text('Grok (xAI) · beta-model')), findsOneWidget);
  });

  testWidgets('an own model asks for its address, the others fold it away', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    // A service with a usual address: the field is folded away.
    expect(find.text('Different address (optional)'), findsOneWidget);
    expect(find.byKey(const ValueKey('field-base-url')), findsNothing);

    await tester.tap(find.byKey(const ValueKey('field-provider')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Own model or other service').last);
    await tester.pumpAndSettle();
    // Without a usual address the field is there, with an example.
    expect(find.text('Different address (optional)'), findsNothing);
    expect(find.byKey(const ValueKey('field-base-url')), findsOneWidget);
    expect(find.textContaining('http://localhost:11434/v1'), findsWidgets);

    await tester.enterText(
      find.byKey(const ValueKey('field-base-url')),
      'http://localhost:11434/v1',
    );
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved.single.provider, 'custom');
    expect(fake.saved.single.baseUrl, 'http://localhost:11434/v1');
  });

  testWidgets('the folded address opens and is saved as an override', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Different address (optional)'));
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const ValueKey('field-base-url')),
      'https://proxy.example/v1',
    );
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved.single.provider, 'openai');
    expect(fake.saved.single.baseUrl, 'https://proxy.example/v1');
  });

  testWidgets('a profile whose service has no key cannot be started', (
    tester,
  ) async {
    // Only the key for OpenAI is stored.
    final fake = FakeCli(
      entries: [
        entryOf(docOf('grok', provider: 'xai')),
        entryOf(
          docOf('local', provider: 'custom', baseUrl: 'http://localhost:11434/v1'),
        ),
        entryOf(docOf('plain')),
      ],
    );
    await open(tester, fake);

    expect(inCard('grok', find.text('Grok (xAI) · some-model')), findsOneWidget);
    expect(inCard('grok', find.text('No key stored for Grok (xAI)')), findsOneWidget);

    // An own model needs no key.
    expect(inCard('local', find.textContaining('No key stored')), findsNothing);
    expect(inCard('plain', find.textContaining('No key stored')), findsNothing);

    // The hint leads to the secrets.
    await tester.tap(inCard('grok', find.text('No key stored for Grok (xAI)')));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('secret-row-xai')), findsOneWidget);
  });

  testWidgets('a program that cannot list the services leaves the window usable', (
    tester,
  ) async {
    final fake = threeProfiles()
      ..providersError = "error: unrecognized subcommand 'providers'";
    await open(tester, fake);

    // The message of the program is at the top; the profiles are still there.
    expect(find.textContaining("unrecognized subcommand 'providers'"), findsOneWidget);
    expect(inCard('study', find.text('Edit')), findsOneWidget);
    expect(inCard('study', find.text('ChatGPT (OpenAI) · some-model')), findsOneWidget);
    expect(find.text('AI keys: 1 of 1 stored'), findsOneWidget);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const ValueKey('field-provider')));
    await tester.pumpAndSettle();
    // The only one on offer is the one service that existed before the choice.
    expect(find.text('Grok (xAI)'), findsNothing);
    await tester.tap(find.text('ChatGPT (OpenAI)').last);
    await tester.pumpAndSettle();

    // An older program does not know the service named along with the models.
    await tester.tap(find.text('Load models'));
    await tester.pumpAndSettle();
    expect(fake.modelRequests.single.provider, isNull);
    await tester.tap(find.text('beta-model'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save'));
    await tester.pumpAndSettle();
    expect(fake.saved.single.provider, 'openai');
  });

  // Nemesus on 20 November 2026 (translated from German): "to set the mother
  // tongue and the neutral language per Discord number", and: "There should
  // also be the function 'Invite'. And then a tick for who is invited."
  group('tables, mother tongues and invitations', () {
    // Host 100 and two more people; the seats belong to nobody yet.
    FakeCli withPeople() => FakeCli(
      entries: [
        entryOf(
          docOf(
            'study',
            people: const [
              Person(id: '100', gender: Gender.male, lang: 'German'),
              Person(id: '200', lang: 'Russian'),
              Person(id: '300', gender: Gender.female),
            ],
          ),
        ),
      ],
    );

    Future<void> edit(WidgetTester tester, FakeCli fake, String profile) async {
      await open(tester, fake);
      await tester.tap(inCard(profile, find.text('Edit')));
      await tester.pumpAndSettle();
    }

    Future<void> choose(WidgetTester tester, String key, String option) async {
      await tester.ensureVisible(find.byKey(ValueKey(key)));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(ValueKey(key)));
      await tester.pumpAndSettle();
      await tester.tap(find.text(option).last);
      await tester.pumpAndSettle();
    }

    // The host is in the profile with only his ID, and both tables belong to
    // him: this is how a profile arrived with "Paste rooms" on 25 November 2026.
    FakeCli hostByIdAlone() => FakeCli(
      entries: [
        entryOf(
          docOf(
            'solo',
            seats: const [
              Seat(channel: '111', lang: 'German', owner: '100'),
              Seat(channel: '222', lang: 'English', owner: '100'),
            ],
          ),
        ),
      ],
    );

    testWidgets('tables that point at the host by their ID follow when that ID is corrected', (
      tester,
    ) async {
      // Measured on 26 November 2026 in Linux Mint: the host's ID corrected
      // under "General", and both tables went on pointing at the old one. The
      // fish would not have written at either of them any more.
      final fake = hostByIdAlone();
      await edit(tester, fake, 'solo');
      await tester.enterText(find.byKey(const ValueKey('field-host')), '100314');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      expect(saved.host, '100314');
      expect(saved.rooms.single.seats.map((s) => s.owner), ['100314', '100314']);
    });

    testWidgets('they follow too when the field was emptied before the new ID was typed', (
      tester,
    ) async {
      final fake = hostByIdAlone();
      await edit(tester, fake, 'solo');
      await tester.enterText(find.byKey(const ValueKey('field-host')), '');
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('field-host')), '4711');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      expect(saved.host, '4711');
      expect(saved.rooms.single.seats.map((s) => s.owner), ['4711', '4711']);
    });

    testWidgets('a table of someone listed under People stays theirs when the host changes', (
      tester,
    ) async {
      final fake = FakeCli(
        entries: [
          entryOf(
            docOf(
              'pair',
              people: const [
                Person(id: '100', name: 'Nemo', lang: 'German'),
                Person(id: '200', name: 'Robin', lang: 'Russian'),
              ],
              seats: const [
                Seat(channel: '111', lang: 'German', owner: 'Nemo'),
                Seat(channel: '222', lang: 'Russian', owner: 'Robin'),
              ],
            ),
          ),
        ],
      );
      await edit(tester, fake, 'pair');
      // Now Robin is the host. Who owns which table stays.
      await tester.enterText(find.byKey(const ValueKey('field-host')), '200');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      expect(saved.host, '200');
      expect(saved.rooms.single.seats.map((s) => s.owner), ['Nemo', 'Robin']);
    });

    testWidgets('whose table and the invitation are saved with the profile', (
      tester,
    ) async {
      final fake = withPeople();
      await edit(tester, fake, 'study');

      await choose(tester, 'seat-0-0-owner', 'You (host) · 100 · German');
      await choose(tester, 'seat-0-1-owner', '200 · Russian');
      await tester.ensureVisible(find.byKey(const ValueKey('person-1-invited')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('person-1-invited')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final doc = fake.saved.single;
      expect(doc.rooms.single.seats.map((s) => s.owner), ['100', '200']);
      expect(doc.people.map((p) => p.invited), [false, true, false]);
      // Everything else about the people stays as it was.
      expect(doc.people.map((p) => p.lang), ['German', 'Russian', null]);
      expect(doc.people.map((p) => p.gender), [Gender.male, null, Gender.female]);
    });

    testWidgets('the language field says when the owner\'s mother tongue applies', (
      tester,
    ) async {
      final fake = withPeople();
      await edit(tester, fake, 'study');
      expect(find.textContaining('mother tongue of the owner applies'), findsNothing);

      await choose(tester, 'seat-0-1-owner', '200 · Russian');
      expect(
        find.text('The mother tongue of the owner applies: Russian'),
        findsOneWidget,
      );

      // No mother tongue is known of this person: then the language of the seat
      // applies, and there is no hint.
      await choose(tester, 'seat-0-1-owner', '300');
      expect(find.textContaining('mother tongue of the owner applies'), findsNothing);

      await choose(tester, 'seat-0-1-owner', '200 · Russian');
      await choose(tester, 'seat-0-1-owner', 'nobody in particular');
      expect(find.textContaining('mother tongue of the owner applies'), findsNothing);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.saved.single.rooms.single.seats.map((s) => s.owner), [null, null]);
    });

    testWidgets('a person carries mother tongue, neutral languages and form', (
      tester,
    ) async {
      final fake = withPeople();
      await edit(tester, fake, 'study');

      await tester.ensureVisible(find.byKey(const ValueKey('person-1-lang')));
      await tester.pumpAndSettle();
      expect(textOf(tester, const ValueKey('person-1-lang')), 'Russian');
      await tester.enterText(find.byKey(const ValueKey('person-1-lang')), 'Polish');
      await tester.enterText(
        find.byKey(const ValueKey('person-1-neutral')),
        'English,  French',
      );
      await choose(tester, 'person-1-form', 'female');

      await tester.ensureVisible(find.text('Add person'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Add person'));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('person-3-discord')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('person-3-discord')), '400');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final people = fake.saved.single.people;
      expect(people[1].lang, 'Polish');
      expect(people[1].neutral, ['English', 'French']);
      expect(people[1].gender, Gender.female);
      // An empty field means: what is in the room applies.
      expect(people[0].neutral, isNull);
      // A new person needs only their ID.
      expect(people[3].id, '400');
      expect(people[3].gender, isNull);
      expect(people[3].lang, isNull);
      expect(people[3].invited, isFalse);
    });

    testWidgets('the host needs no invitation: the box is ticked and fixed', (
      tester,
    ) async {
      final fake = withPeople();
      await edit(tester, fake, 'study');
      await tester.ensureVisible(find.byKey(const ValueKey('person-0-invited')));
      await tester.pumpAndSettle();

      Checkbox box(int person) =>
          tester.widget<Checkbox>(find.byKey(ValueKey('person-$person-invited')));
      expect(box(0).value, isTrue);
      expect(box(0).onChanged, isNull);
      expect(box(1).value, isFalse);
      expect(box(1).onChanged, isNotNull);
      // Whoever you invite, you pay for. That is said next to it.
      expect(find.textContaining('on your key'), findsWidgets);

      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      // The tick at the host is only shown. In the profile it changes nothing.
      expect(fake.saved.single.people[0].invited, isFalse);
    });

    testWidgets('a profile with tables goes back out unchanged', (tester) async {
      final fake = FakeCli(entries: [entryOf(tablesDoc('pair'))]);
      await edit(tester, fake, 'pair');
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.saved.single.toJson(), tablesDoc('pair').toJson());
    });

    testWidgets('the card says whom this fish translates for', (tester) async {
      final fake = FakeCli(
        entries: [
          // A profile from the time before the tables.
          entryOf(docOf('old-style')),
          // The host has invited his guest.
          entryOf(tablesDoc('pair')),
          // The guest is not invited: at that table the fish only reads along.
          entryOf(tablesDoc('watch', guestInvited: false)),
        ],
      );
      await open(tester, fake);

      expect(inCard('old-style', find.text('Translates at every table')), findsOneWidget);
      expect(inCard('old-style', find.textContaining('read only')), findsNothing);

      expect(
        inCard('pair', find.text('Translates for you and 1 invited guest')),
        findsOneWidget,
      );
      expect(inCard('pair', find.textContaining('read only')), findsNothing);
      // The languages of the tables are the mother tongues of their owners.
      expect(inCard('pair', find.text('German ⇄ Russian')), findsOneWidget);

      expect(inCard('watch', find.text('Translates for you')), findsOneWidget);
      expect(inCard('watch', find.text('1 table is read only')), findsOneWidget);
    });
  });

  testWidgets('one switch turns the fish on and off for all profiles', (tester) async {
    final fake = FakeCli(entries: [entryOf(docOf('study')), entryOf(docOf('other'))]);
    await open(tester, fake);
    expect(find.text('Switch on'), findsOneWidget);

    await tester.tap(find.byKey(const ValueKey('fish-switch')));
    await tester.pumpAndSettle();
    // One fish for all. Until it says what it serves, the word is "Starting".
    expect(fake.runs, 1);
    expect(inCard('study', find.text('Starting')), findsOneWidget);
    expect(inCard('other', find.text('Starting')), findsOneWidget);

    fake.lastRun!.emit('rusty-fish: [study] serving');
    fake.lastRun!.emit('rusty-fish: [other] serving');
    fake.lastRun!.emit('rusty-fish: connected to Discord as Rusty Fish');
    await tester.pumpAndSettle();
    expect(inCard('study', find.text('Running')), findsOneWidget);
    expect(inCard('other', find.text('Running')), findsOneWidget);
    expect(find.text('Switch off · 2 of 2 running'), findsOneWidget);

    await tester.tap(inCard('study', find.textContaining('Log')));
    await tester.pumpAndSettle();
    // Every line carries the time at which it arrived.
    expect(
      find.textContaining('2026-11-21 03:02:52  rusty-fish: connected to Discord as Rusty Fish'),
      findsOneWidget,
    );

    await tester.tap(find.byKey(const ValueKey('fish-switch')));
    await tester.pumpAndSettle();
    expect(fake.lastRun!.stopped, isTrue);
    expect(inCard('study', find.text('Stopped')), findsOneWidget);
    expect(inCard('other', find.text('Stopped')), findsOneWidget);
    expect(find.text('Switch on'), findsOneWidget);
  });

  testWidgets('the log also goes to a file, and the window says where', (
    tester,
  ) async {
    final written = <String>[];
    final opened = <String>[];
    final fake = FakeCli(entries: [entryOf(docOf('study'))]);
    await open(
      tester,
      fake,
      openLog: (dir, profile) {
        opened.add('$dir | $profile');
        return OpenLog(r'C:\fish\logs\study.log', written.add);
      },
    );

    await switchOn(tester, fake, serving: ['study']);
    fake.lastRun!.emit('rusty-fish: connected to Discord as Rusty Fish');
    await tester.pumpAndSettle();
    await tester.tap(inCard('study', find.textContaining('Log')));
    await tester.pumpAndSettle();

    expect(opened, [r'C:\fish\profiles | study']);
    expect(written, [
      '2026-11-21 03:02:52  rusty-fish: [study] serving',
      '2026-11-21 03:02:52  rusty-fish: connected to Discord as Rusty Fish',
    ]);
    expect(find.text(r'Also written to C:\fish\logs\study.log'), findsOneWidget);
  });

  testWidgets('a log file that fails says so once and the fish keeps running', (
    tester,
  ) async {
    final fake = FakeCli(entries: [entryOf(docOf('study'))]);
    await open(
      tester,
      fake,
      openLog: (dir, profile) => OpenLog(
        r'C:\fish\logs\study.log',
        (line) => throw const FormatException('disk full'),
      ),
    );

    await switchOn(tester, fake, serving: ['study']);
    fake.lastRun!.emit('rusty-fish: one');
    fake.lastRun!.emit('rusty-fish: two');
    await tester.pumpAndSettle();
    await tester.tap(inCard('study', find.textContaining('Log')));
    await tester.pumpAndSettle();

    expect(inCard('study', find.text('Running')), findsOneWidget);
    // The line "serving", the message about the file, and the two after it.
    expect(find.textContaining('Log (4 lines)'), findsOneWidget);
    expect(find.textContaining('cannot write the log file'), findsOneWidget);
    expect(find.textContaining('Also written to'), findsNothing);
  });

  testWidgets('a fish that ends on its own says why', (tester) async {
    final fake = FakeCli(entries: [entryOf(docOf('study'))]);
    await open(tester, fake);

    await switchOn(tester, fake);
    fake.lastRun!.emit('rusty-fish: Discord bot token not stored');
    await tester.pump();
    fake.lastRun!.end(1);
    await tester.pumpAndSettle();

    expect(inCard('study', find.text('Stopped')), findsOneWidget);
    expect(find.textContaining('Discord bot token not stored'), findsWidgets);
    // The reason is there in the fish's wording, without a timestamp; that
    // belongs only in the log, and the log is still closed here.
    expect(find.textContaining('2026-11-21'), findsNothing);
  });

  testWidgets('a start the program refuses says why', (tester) async {
    final fake = FakeCli(entries: [entryOf(docOf('study'))]);
    fake.runError = 'another profile is already running';
    await open(tester, fake);

    await switchOn(tester, fake);
    expect(find.textContaining('another profile is already running'), findsOneWidget);
    expect(inCard('study', find.text('Stopped')), findsOneWidget);
  });

  testWidgets('loading the models offers them for the model field', (
    tester,
  ) async {
    final fake = threeProfiles();
    await open(tester, fake);

    await tester.tap(inCard('study', find.text('Edit')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Load models'));
    await tester.pumpAndSettle();
    // What is asked for are the models of the service the profile names.
    expect(fake.modelRequests.single.provider, 'openai');
    await tester.tap(find.text('beta-model'));
    await tester.pumpAndSettle();
    expect(textOf(tester, const ValueKey('field-model')), 'beta-model');
  });

  testWidgets('without the program the window says where it looked', (
    tester,
  ) async {
    await tester.pumpWidget(
      const DeskApp(
        cli: null,
        refreshEvery: null,
        location: FishLocation(
          found: null,
          checked: [r'X:\app\rusty-fish.exe', r'X:\target\debug\rusty-fish.exe'],
        ),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.textContaining('rusty-fish was not found'), findsOneWidget);
    expect(find.text(r'X:\app\rusty-fish.exe'), findsOneWidget);
    expect(find.text(r'X:\target\debug\rusty-fish.exe'), findsOneWidget);
  });
}

// Start arguments: the window can open straight into a particular view.
void startRequests() {
  testWidgets('the window can open straight into editing a profile', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1500, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      DeskApp(
        cli: threeProfiles(),
        refreshEvery: null,
        today: () => today,
        startWith: const StartRequest.edit('study'),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('Edit study'), findsOneWidget);
    expect(textOf(tester, const ValueKey('field-name')), 'study');
  });

  test('start arguments are read, anything else opens the overview', () {
    expect(StartRequest.fromArgs(const []), isNull);
    expect(StartRequest.fromArgs(const ['--whatever']), isNull);
    expect(StartRequest.fromArgs(const ['--edit']), isNull);
    expect(StartRequest.fromArgs(const ['--edit', 'tea'])!.profile, 'tea');
    expect(StartRequest.fromArgs(const ['--new'])!.newProfile, isTrue);
    expect(StartRequest.fromArgs(const ['--secrets'])!.secrets, isTrue);
    // With `--at` the form opens straight at a section.
    expect(StartRequest.fromArgs(const ['--edit', 'tea'])!.section, isNull);
    final at = StartRequest.fromArgs(const ['--edit', 'tea', '--at', 'people'])!;
    expect(at.profile, 'tea');
    expect(at.section, 'people');
  });

  group('names the host gives', () {
    // Nemo is the host. Robin has a table but no ID yet.
    FakeCli withNames() => FakeCli(
      entries: [
        entryOf(
          docOf(
            'tea',
            people: const [
              Person(id: '100', name: 'Nemo', lang: 'German'),
              Person(name: 'Robin', lang: 'Russian', invited: true),
            ],
            seats: const [
              Seat(channel: '111', lang: 'German', owner: 'Nemo'),
              Seat(channel: '222', lang: 'English', owner: 'Robin'),
            ],
          ),
        ),
      ],
    );

    testWidgets('the card shows for whom the tables are built and over which door', (tester) async {
      await open(tester, withNames());

      expect(inCard('tea', find.text('Nemo · German ⇄ Robin · Russian')), findsOneWidget);
      expect(inCard('tea', find.text('Translates for you and Robin')), findsOneWidget);
      expect(
        inCard('tea', find.text('Discord ⇄ Discord · not end-to-end encrypted')),
        findsOneWidget,
      );
    });

    testWidgets('a name is typed once and the table follows it', (tester) async {
      final fake = withNames();
      await open(tester, fake);
      await tester.tap(inCard('tea', find.text('Edit')));
      await tester.pumpAndSettle();

      await tester.ensureVisible(find.byKey(const ValueKey('person-1-name')));
      await tester.pumpAndSettle();
      expect(textOf(tester, const ValueKey('person-1-name')), 'Robin');
      expect(textOf(tester, const ValueKey('person-1-discord')), '', reason: 'no id yet');
      // The host is there with his name and is recognised as such.
      expect(textOf(tester, const ValueKey('person-0-name')), 'Nemo');
      expect(find.text('This is you, the host.'), findsOneWidget);

      await tester.enterText(find.byKey(const ValueKey('person-1-name')), 'Robin Goodfellow');
      await tester.enterText(find.byKey(const ValueKey('person-1-discord')), '200');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      expect(saved.people[1].name, 'Robin Goodfellow');
      expect(saved.people[1].id, '200');
      expect(saved.people[1].invited, isTrue);
      // The table still points at the same person, under the new name.
      expect(saved.rooms.single.seats[1].owner, 'Robin Goodfellow');
      expect(saved.rooms.single.seats[0].owner, 'Nemo');
    });

    testWidgets('emptying the id before typing a name does not take the table away', (
      tester,
    ) async {
      // Guest 200 has an ID and a table, but no name yet.
      final fake = FakeCli(entries: [entryOf(tablesDoc('pair'))]);
      await open(tester, fake);
      await tester.tap(inCard('pair', find.text('Edit')));
      await tester.pumpAndSettle();

      await tester.ensureVisible(find.byKey(const ValueKey('person-1-discord')));
      await tester.pumpAndSettle();
      // First empty the ID, then type the name: for a moment the person has
      // neither.
      await tester.enterText(find.byKey(const ValueKey('person-1-discord')), '');
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('person-1-name')), 'Robin');
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      expect(saved.people[1].name, 'Robin');
      expect(saved.people[1].id, '');
      expect(saved.rooms.single.seats[1].owner, 'Robin', reason: 'the table is still Robin\'s');
    });

    testWidgets('a profile that points at people by id opens with their names', (tester) async {
      // This is how it stands in a profile from before 21 November 2026 to which
      // someone has given names by hand: the tables still point with IDs.
      final fake = FakeCli(
        entries: [
          entryOf(
            docOf(
              'tea',
              people: const [
                Person(id: '100', name: 'Nemo'),
                Person(id: '200', name: 'Robin', invited: true),
              ],
              seats: const [
                Seat(channel: '111', lang: 'German', owner: '100'),
                Seat(channel: '222', lang: 'Russian', owner: '200'),
              ],
            ),
          ),
        ],
      );
      await open(tester, fake);
      expect(inCard('tea', find.text('Nemo · German ⇄ Robin · Russian')), findsOneWidget);
      expect(inCard('tea', find.text('Translates for you and Robin')), findsOneWidget);

      await tester.tap(inCard('tea', find.text('Edit')));
      await tester.pumpAndSettle();
      expect(find.textContaining('not listed under People'), findsNothing);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      // Saved, the tables point at their owners by name.
      expect(fake.saved.single.rooms.single.seats.map((s) => s.owner), ['Nemo', 'Robin']);
    });
  });

  group('one switch for all profiles', () {
    FakeCli two() => FakeCli(entries: [entryOf(docOf('tea')), entryOf(docOf('probe'))]);

    Future<void> openLogOf(WidgetTester tester, String profile) async {
      await tester.ensureVisible(inCard(profile, find.textContaining('Log')));
      await tester.tap(inCard(profile, find.textContaining('Log')));
      await tester.pumpAndSettle();
    }

    ButtonStyleButton deleteOf(WidgetTester tester, String profile) =>
        tester.widget<ButtonStyleButton>(
          inCard(
            profile,
            find.ancestor(of: find.text('Delete'), matching: find.bySubtype<ButtonStyleButton>()),
          ),
        );

    testWidgets('no card has a switch of its own', (tester) async {
      final fake = two();
      await open(tester, fake);
      expect(find.text('Start'), findsNothing);
      expect(find.text('Stop'), findsNothing);
      await switchOn(tester, fake, serving: ['tea', 'probe']);
      expect(find.text('Start'), findsNothing);
      expect(find.text('Stop'), findsNothing);
    });

    testWidgets('every card shows the lines about its own profile and about the whole fish', (
      tester,
    ) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);
      final fish = fake.lastRun!;

      fish.emit('rusty-fish: connected to Discord as Rusty Fish');
      fish.emit('rusty-fish: [tea] consent stored');
      fish.emit('rusty-fish: [probe] catching up on 2 missed message(s)');
      await tester.pumpAndSettle();
      await openLogOf(tester, 'tea');
      await openLogOf(tester, 'probe');

      const at = '2026-11-21 03:02:52  ';
      final tea = tester.widget<Text>(inCard('tea', find.textContaining('connected to Discord')));
      final probe = tester.widget<Text>(inCard('probe', find.textContaining('connected to Discord')));
      // What concerns the whole fish is in both.
      expect(tea.data, contains('${at}rusty-fish: connected to Discord as Rusty Fish'));
      expect(probe.data, contains('${at}rusty-fish: connected to Discord as Rusty Fish'));
      // What concerns one profile, only in that one.
      expect(tea.data, contains('[tea] consent stored'));
      expect(tea.data, isNot(contains('[probe]')));
      expect(probe.data, contains('[probe] catching up'));
      expect(probe.data, isNot(contains('[tea]')));
    });

    testWidgets('a profile the fish cannot start says why, and the others go on', (
      tester,
    ) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea']);
      expect(inCard('probe', find.text('Starting')), findsOneWidget);

      // This is how the fish answers when two profiles name the same channel.
      fake.lastRun!.emit(
        'rusty-fish: [probe] cannot start: channel 222 already belongs to profile "tea", which is running',
      );
      await tester.pumpAndSettle();
      expect(inCard('probe', find.text('Stopped')), findsOneWidget);
      expect(
        inCard(
          'probe',
          find.text('channel 222 already belongs to profile "tea", which is running'),
        ),
        findsOneWidget,
      );
      expect(inCard('tea', find.text('Running')), findsOneWidget);
      expect(fake.lastRun!.stopped, isFalse);
      // The switch says how many are really running.
      expect(find.text('Switch off · 1 of 2 running'), findsOneWidget);
    });

    // Since 23 November 2026: a profile with tables at Discord and at Matrix
    // runs at both doors or not at all. If the fish stops it because one door
    // cannot serve it, the reason is on the card, even if the other door has
    // only just reported it as served.
    testWidgets('a profile stopped because one of its doors fails says why on its card', (
      tester,
    ) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);

      const why =
          'the Matrix door cannot serve it (the fish is not in this room), and a profile with '
          'tables at two doors runs at both or not at all';
      fake.lastRun!.emit('rusty-fish: [probe] cannot start: the fish is not in this room');
      // The other door had already taken it up and reports that only now.
      fake.lastRun!.emit('rusty-fish: [probe] serving');
      fake.lastRun!.emit('rusty-fish: [probe] no longer serving');
      fake.lastRun!.emit('rusty-fish: [probe] stopped: $why');
      await tester.pumpAndSettle();
      expect(inCard('probe', find.text('Stopped')), findsOneWidget);
      expect(inCard('probe', find.text(why)), findsOneWidget);
      expect(inCard('tea', find.text('Running')), findsOneWidget);
      expect(find.text('Switch off · 1 of 2 running'), findsOneWidget);
    });

    testWidgets('when the fish ends by itself the window says why, once', (tester) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);

      fake.lastRun!.emit('rusty-fish: the Discord connection ended: gone');
      await tester.pumpAndSettle();
      fake.lastRun!.end(1);
      await tester.pumpAndSettle();
      expect(inCard('tea', find.text('Stopped')), findsOneWidget);
      expect(inCard('probe', find.text('Stopped')), findsOneWidget);
      // It concerns the whole fish, so it is at the top and not on every card.
      expect(find.text('rusty-fish: the Discord connection ended: gone'), findsOneWidget);
      expect(find.text('Switch on'), findsOneWidget);
    });

    testWidgets('a profile changed while the fish is on is loaded again, the others undisturbed', (
      tester,
    ) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);
      final fish = fake.lastRun!;

      await tester.tap(inCard('probe', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      // No off and on for all: only this one profile is loaded again.
      expect(fish.said, ['restart probe']);
      expect(fish.stopped, isFalse);
      expect(fake.runs, 1);
      expect(inCard('probe', find.text('Starting')), findsOneWidget);
      expect(inCard('tea', find.text('Running')), findsOneWidget);

      fish.emit('rusty-fish: [probe] serving');
      await tester.pumpAndSettle();
      expect(inCard('probe', find.text('Running')), findsOneWidget);
    });

    testWidgets('a changed profile that cannot be loaded keeps running as it was', (tester) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);
      await tester.tap(inCard('probe', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      fake.lastRun!.emit('rusty-fish: [probe] cannot restart: Claude API key not stored');
      await tester.pumpAndSettle();
      expect(inCard('probe', find.text('Running')), findsOneWidget);
      expect(
        inCard('probe', find.textContaining('Still running with the settings from before')),
        findsOneWidget,
      );
    });

    testWidgets('a profile created while the fish is on joins it', (tester) async {
      final fake = two();
      await open(tester, fake);
      await switchOn(tester, fake, serving: ['tea', 'probe']);

      await tester.tap(inCard('tea', find.text('Duplicate')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.lastRun!.said, ['start tea-copy']);
      expect(inCard('tea-copy', find.text('Starting')), findsOneWidget);
    });

    testWidgets('a profile can be deleted only while the fish is off', (tester) async {
      final fake = two();
      await open(tester, fake);
      expect(deleteOf(tester, 'tea').onPressed, isNotNull);
      await switchOn(tester, fake, serving: ['tea', 'probe']);
      expect(deleteOf(tester, 'tea').onPressed, isNull);
      expect(deleteOf(tester, 'probe').onPressed, isNull);
    });

    testWidgets('saving a profile while the fish is off starts nothing', (tester) async {
      final fake = two();
      await open(tester, fake);
      await tester.tap(inCard('probe', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(fake.runs, 0);
      expect(inCard('probe', find.text('Stopped')), findsOneWidget);
    });
  });

  group('where the AI reads', () {
    testWidgets('every card says where its sentences go', (tester) async {
      final fake = FakeCli(
        entries: [
          entryOf(
            docOf('cloud'),
            ai: const AiReach(service: 'api.openai.com', place: 'outside'),
          ),
          entryOf(
            docOf('home', provider: 'custom', baseUrl: 'http://localhost:11434/v1'),
            ai: const AiReach(service: 'localhost:11434', place: 'this_machine'),
          ),
          // An older program does not name the place.
          entryOf(docOf('old')),
        ],
      );
      await open(tester, fake);

      expect(
        inCard('cloud', find.text('Sends to an outside service · api.openai.com')),
        findsOneWidget,
      );
      expect(inCard('home', find.text('Sends to this PC · localhost:11434')), findsOneWidget);
      expect(inCard('old', find.textContaining('Sends to')), findsNothing);
    });
  });

  group('rooms shared with someone who brings a fish of their own', () {
    // Nemo is the host and has invited Robin.
    FakeCli hosted() => FakeCli(
      entries: [
        entryOf(
          docOf(
            'tea',
            people: const [
              Person(id: '100', name: 'Nemo', lang: 'German'),
              Person(id: '200', name: 'Robin', lang: 'Russian', invited: true),
            ],
            seats: const [
              Seat(channel: '111', lang: 'German', owner: 'Nemo'),
              Seat(channel: '222', lang: 'English', owner: 'Robin'),
            ],
          ),
        ),
        entryOf(docOf('study')),
      ],
    );

    /// Intercepts what the window puts on the clipboard.
    List<String> clipboardOf(WidgetTester tester) {
      final copied = <String>[];
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (call) async {
          if (call.method == 'Clipboard.setData') {
            copied.add('${(call.arguments as Map)['text']}');
          }
          return null;
        },
      );
      addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          null,
        ),
      );
      return copied;
    }

    testWidgets('one click on the card copies the rooms as text', (tester) async {
      final copied = clipboardOf(tester);
      await open(tester, hosted());
      await tester.tap(find.byKey(const ValueKey('share-tea')));
      await tester.pumpAndSettle();

      final shared = readSharedRooms(copied.single)!;
      expect(shared.rooms.single.seats.map((s) => s.channel), ['111', '222']);
      expect(shared.people.map((p) => p.name), ['Nemo', 'Robin']);
      // The window adds what is in the text and what is not.
      expect(find.textContaining('No key, no token'), findsOneWidget);
    });

    testWidgets('the other person pastes them and says who they are', (tester) async {
      final copied = clipboardOf(tester);
      final fake = hosted();
      await open(tester, fake);
      await tester.tap(find.byKey(const ValueKey('share-tea')));
      await tester.pumpAndSettle();
      final text = copied.single;

      // Robin, at their own machine, enters the room into a profile of their own.
      await tester.tap(inCard('study', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('shared-rooms-text')), text);
      await tester.tap(find.byKey(const ValueKey('read-shared-rooms')));
      await tester.pumpAndSettle();
      expect(find.text('Found one room:'), findsOneWidget);
      expect(find.text('Nemo · German ⇄ Robin · Russian'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('shared-me')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Robin').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('use-shared-rooms')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      // The same room, without a single letter typed by hand.
      final seats = saved.rooms.single.seats;
      expect(seats.map((s) => s.channel), ['111', '222']);
      expect(seats.map((s) => s.owner), ['Nemo', 'Robin']);
      expect(saved.people.map((p) => p.id), ['100', '200']);
      // Robin is the host here, and nobody is invited.
      expect(saved.host, 'Robin');
      expect(saved.people.every((p) => !p.invited), isTrue);
    });

    testWidgets('a host who is only an ID at their own tables can say so too', (tester) async {
      // Measured on 25 November 2026 in Linux Mint: when there was no person in
      // the profile, the choice offered nobody, and the ID was typed by hand.
      final text = shareRoomsText(
        docOf(
          'solo',
          seats: const [
            Seat(channel: '111', lang: 'German', owner: '300'),
            Seat(channel: '222', lang: 'English', owner: '300'),
          ],
        ),
      );
      final fake = hosted();
      await open(tester, fake);
      await tester.tap(inCard('study', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('shared-rooms-text')), text);
      await tester.tap(find.byKey(const ValueKey('read-shared-rooms')));
      await tester.pumpAndSettle();
      expect(find.text('German ⇄ English'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('shared-me')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('300').last);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('use-shared-rooms')));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();

      final saved = fake.saved.single;
      // The host is the ID the tables belong to, without typing.
      expect(saved.host, '300');
      expect(saved.rooms.single.seats.map((s) => s.owner), ['300', '300']);
      expect(saved.people, isEmpty);
    });

    testWidgets('a text that is no room text says so and changes nothing', (tester) async {
      final fake = hosted();
      await open(tester, fake);
      await tester.tap(inCard('study', find.text('Edit')));
      await tester.pumpAndSettle();
      await tester.ensureVisible(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const ValueKey('paste-rooms')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const ValueKey('shared-rooms-text')), 'hello there');
      await tester.tap(find.byKey(const ValueKey('read-shared-rooms')));
      await tester.pumpAndSettle();
      expect(find.textContaining('This is not a room text'), findsOneWidget);
      expect(find.byKey(const ValueKey('use-shared-rooms')), findsNothing);

      // The button of the window, not that of the form behind it.
      await tester.tap(find.text('Cancel').last);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      // The profile has stayed as it was.
      expect(fake.saved.single.rooms.single.seats.map((s) => s.channel), ['111', '222']);
      expect(fake.saved.single.host, '100');
    });
  });

  group('light or dark', () {
    Future<void> openWith(WidgetTester tester, ThemeChoice choice) async {
      tester.view.physicalSize = const Size(1500, 1000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        DeskApp(
          cli: FakeCli(entries: [entryOf(docOf('study'))]),
          refreshEvery: null,
          today: () => today,
          theme: choice,
        ),
      );
      await tester.pumpAndSettle();
    }

    Brightness shown(WidgetTester tester) =>
        Theme.of(tester.element(find.byKey(const ValueKey('profile-study')))).brightness;

    testWidgets('one click turns the whole window dark, another one light again', (tester) async {
      final remembered = <ThemeMode>[];
      await openWith(tester, ThemeChoice(initial: ThemeMode.light, remember: remembered.add));
      expect(shown(tester), Brightness.light);
      expect(find.byTooltip('Switch to dark'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('toggle-theme')));
      await tester.pumpAndSettle();
      expect(shown(tester), Brightness.dark);
      expect(find.byTooltip('Switch to light'), findsOneWidget);

      await tester.tap(find.byKey(const ValueKey('toggle-theme')));
      await tester.pumpAndSettle();
      expect(shown(tester), Brightness.light);
      expect(remembered, [ThemeMode.dark, ThemeMode.light]);
    });

    testWidgets('a choice from last time is there when the window opens', (tester) async {
      await openWith(tester, ThemeChoice(initial: ThemeMode.dark));
      expect(shown(tester), Brightness.dark);
    });
  });
}
