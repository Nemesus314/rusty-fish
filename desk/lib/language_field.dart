// A field for a language that suggests while you type.
//
// Nemesus on 24 November 2026 (translated from German): "At the moment you have
// to enter the languages manually. That could cause errors. It would be better
// if suggestions came up, depending on what I type. For example I type Ko and
// it is completed to Korean."
//
// The list is named by the program (`languages --json`); the window does not
// invent one of its own. The field remains a free field: whoever types
// something that is not on the list keeps it. If the program does not know the
// call (older version), the list is empty and the field behaves as before.

import 'package:material_ui/material_ui.dart';

import 'model.dart';

/// A suggestion and the text that is in the field after it is chosen.
typedef _Option = ({String name, String? via, String result});

class LanguageField extends StatefulWidget {
  const LanguageField({
    super.key,
    required this.fieldKey,
    required this.controller,
    required this.languages,
    required this.decoration,
    this.many = false,
  });

  /// The key of the text field itself, under which it has always been found.
  final Key fieldKey;
  final TextEditingController controller;
  final List<Language> languages;
  final InputDecoration decoration;

  /// Several languages, separated by commas: suggestions are made for the last
  /// one, those before it stay.
  final bool many;

  @override
  State<LanguageField> createState() => _LanguageFieldState();
}

class _LanguageFieldState extends State<LanguageField> {
  final _focus = FocusNode();

  @override
  void initState() {
    super.initState();
    // The hint under the field depends on what is in it and on whether someone
    // is typing in it right now.
    _focus.addListener(_changed);
    widget.controller.addListener(_changed);
  }

  @override
  void didUpdateWidget(LanguageField old) {
    super.didUpdateWidget(old);
    if (old.controller != widget.controller) {
      old.controller.removeListener(_changed);
      widget.controller.addListener(_changed);
    }
  }

  @override
  void dispose() {
    widget.controller.removeListener(_changed);
    _focus.dispose();
    super.dispose();
  }

  void _changed() {
    if (mounted) {
      setState(() {});
    }
  }

  /// If there is a word in the field that is not on the list, the window says
  /// so below it. Not while typing: then every beginning of a name is not yet a
  /// name, and the suggestions are open anyway.
  String? get _hint => _focus.hasFocus
      ? null
      : languageHint(widget.languages, widget.controller.text, many: widget.many);

  List<_Option> _options(String text) {
    // With several languages only what comes after the last comma counts.
    final cut = widget.many ? text.lastIndexOf(',') + 1 : 0;
    final head = text.substring(0, cut);
    return [
      for (final hit in suggestLanguages(widget.languages, text.substring(cut)))
        (name: hit.name, via: hit.via, result: head.isEmpty ? hit.name : '$head ${hit.name}'),
    ];
  }

  @override
  Widget build(BuildContext context) {
    return RawAutocomplete<_Option>(
      textEditingController: widget.controller,
      focusNode: _focus,
      displayStringForOption: (option) => option.result,
      optionsBuilder: (value) => _options(value.text),
      fieldViewBuilder: (context, controller, focus, onSubmitted) {
        final hint = _hint;
        final theme = Theme.of(context);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            TextField(
              key: widget.fieldKey,
              controller: controller,
              focusNode: focus,
              decoration: widget.decoration,
              // Enter key: the highlighted suggestion, if one is open.
              onSubmitted: (_) => onSubmitted(),
            ),
            // Below the field and its own helper text, not in its place: that
            // one says what the field is for, this one what is in it.
            if (hint != null)
              Padding(
                padding: const EdgeInsets.only(top: 4),
                child: Text(
                  hint,
                  key: ValueKey('language-hint-${(widget.fieldKey as ValueKey).value}'),
                  style: theme.textTheme.bodySmall?.copyWith(color: theme.colorScheme.tertiary),
                ),
              ),
          ],
        );
      },
      optionsViewBuilder: (context, onSelected, options) {
        // After a choice Flutter keeps the old suggestions and showed them
        // again as soon as the field got the focus again. So only what the
        // current text still has suggestions for is shown.
        if (_options(widget.controller.text).isEmpty) {
          return const SizedBox.shrink();
        }
        final list = options.toList();
        return Align(
          alignment: Alignment.topLeft,
          child: Material(
            elevation: 4,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 232),
              child: ListView.builder(
                padding: EdgeInsets.zero,
                shrinkWrap: true,
                itemCount: list.length,
                itemBuilder: (context, index) {
                  final option = list[index];
                  final via = option.via;
                  final theme = Theme.of(context);
                  return InkWell(
                    key: ValueKey('suggest-${option.name}'),
                    onTap: () => onSelected(option),
                    child: Container(
                      width: double.infinity,
                      color: AutocompleteHighlightedOption.of(context) == index
                          ? theme.focusColor
                          : null,
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(option.name),
                          // Found through another name: that name is written
                          // small below it, so that it is clear why.
                          if (via != null)
                            Text(
                              via,
                              style: theme.textTheme.bodySmall?.copyWith(color: theme.hintColor),
                            ),
                        ],
                      ),
                    ),
                  );
                },
              ),
            ),
          ),
        );
      },
    );
  }
}
