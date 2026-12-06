// About the program: what it is built for and who built it.
//
// Nemesus on 21 November 2026 (translated from German): "It would slowly be
// time for an About button. Then a second window should open. It could then say
// what the thing is built for, who I am, as well as website and Github address?
// Possibly with a pretty picture?"
//
// Decided by him on 20 November 2026: the name is given both ways, "Nemesus"
// and the legal name, and as address only the website.
//
// Named gaps, until he fills them:
// - There is no picture yet.
//
// Fischlein wrote the text about the program at his word; the sentence about
// him is his own (both 24 November 2026).
//
// Since 24 November 2026 Rusty Fish has been published, under the AGPL 3 or
// later (both decided by him on that day). Until then this place held his
// profile on GitHub and the sentence that the fish is not there yet.

import 'package:flutter/services.dart' show Clipboard, ClipboardData;
import 'package:material_ui/material_ui.dart';

/// The version of the window, as it is also written in `pubspec.yaml`. A test
/// keeps the two the same.
const deskVersion = '0.4.6';

/// Who built the program.
const madeBy = 'Nemesus (Christian Ermisch)';

/// His website.
const website = 'christianermisch.com';

/// Where the source code of Rusty Fish is. Whoever runs a modified fish owes
/// its guests the source code of that fish; this address is that of the
/// unmodified one.
const github = 'github.com/Nemesus314/rusty-fish';

/// The licence, in one sentence. The wording in `LICENSE` is what binds.
const licenseLine =
    'Rusty Fish is free software under the GNU Affero General Public License, '
    'version 3 or later, and comes without any warranty.';

/// What the program is built for.
///
/// Nemesus on 24 November 2026 (translated from German): "the About window
/// text, please write it yourself. You know more about the thing than I do."
/// Until then a draft stood here that knew only Discord channels and the own
/// PC; since then there are Matrix rooms and the server. The text says what the
/// fish does and advertises nothing.
const purpose =
    'Rusty Fish lets people talk to each other, each in their own language. '
    'Everyone writes at the table of their language, in a Discord channel or a Matrix room, '
    'and an AI translates in passing, '
    'so that nobody has to meet in a language that belongs to neither of them.';

const principles =
    'You run it yourself, on your own PC or server, with an AI service and a key you choose. '
    'It asks everyone once before it lets an AI read their words, '
    'and it says where those words go.';

/// Who he is, in his own words of 24 November 2026, put into English and into
/// the third person; the same sentence as in the guide.
const aboutHim =
    'He codes, writes and makes videos. What drives him is the wish for '
    'meaningful connections between people, worldwide.';

/// Opens the window about the program.
Future<void> showAbout(BuildContext context) {
  return showDialog<void>(context: context, builder: (_) => const AboutFish());
}

class AboutFish extends StatelessWidget {
  const AboutFish({super.key});

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final small = theme.textTheme.bodySmall;
    return Dialog(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 560),
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: SelectionArea(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(Icons.translate, size: 40, color: theme.colorScheme.primary),
                    const SizedBox(width: 16),
                    Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('Rusty Fish', style: theme.textTheme.headlineSmall),
                        Text('Version $deskVersion', style: small),
                      ],
                    ),
                  ],
                ),
                const SizedBox(height: 20),
                Text('What it is for', style: theme.textTheme.titleMedium),
                const SizedBox(height: 6),
                const Text(purpose),
                const SizedBox(height: 8),
                const Text(principles),
                const SizedBox(height: 20),
                Text('Who made it', style: theme.textTheme.titleMedium),
                const SizedBox(height: 6),
                const Text(madeBy),
                const SizedBox(height: 4),
                const Text(aboutHim),
                Row(
                  children: [
                    const Text(website),
                    // Without a package of its own the window cannot open a
                    // browser. Copying always works.
                    IconButton(
                      key: const ValueKey('copy-website'),
                      tooltip: 'Copy the address',
                      iconSize: 18,
                      onPressed: () => Clipboard.setData(const ClipboardData(text: website)),
                      icon: const Icon(Icons.copy),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Text('Source code', style: theme.textTheme.titleMedium),
                const SizedBox(height: 6),
                Row(
                  children: [
                    const Text(github),
                    IconButton(
                      key: const ValueKey('copy-github'),
                      tooltip: 'Copy the address',
                      iconSize: 18,
                      onPressed: () => Clipboard.setData(const ClipboardData(text: github)),
                      icon: const Icon(Icons.copy),
                    ),
                  ],
                ),
                const Text(licenseLine),
                const SizedBox(height: 20),
                Align(
                  alignment: Alignment.centerRight,
                  child: FilledButton(
                    onPressed: () => Navigator.of(context).pop(),
                    child: const Text('Close'),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
