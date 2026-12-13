import 'package:material_ui/material_ui.dart';

class ColorUtils {
  static Color getReadableTextColor(Color bg) {
    final brightness = ThemeData.estimateBrightnessForColor(bg);
    return brightness == Brightness.dark ? Colors.white : Colors.black;
  }
}
