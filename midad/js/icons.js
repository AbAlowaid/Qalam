// Line icons Midad needs beyond the shared set (20 x 20 grid, 1.6 stroke, round caps).
import { addIcons, icon, warraqMark, hasIcon } from '../../sheets/js/icons.js';

addIcons({
  bulletList: 'M8 5.5 H16.5 M8 10 H16.5 M8 14.5 H16.5 M3.8 5.5 H4.2 M3.8 10 H4.2 M3.8 14.5 H4.2',
  numberList: 'M8.5 5.5 H16.5 M8.5 10 H16.5 M8.5 14.5 H16.5 M3.3 4.4 L4.6 3.8 V7.2 M3.3 9.4 C3.5 8.3 5.3 8.5 5.2 9.6 C5.1 10.3 3.4 10.9 3.3 11.7 H5.3 M3.3 13.6 H5 L4.2 14.4 C5.4 14.3 5.5 16.2 4.2 16.2 C3.7 16.2 3.4 16 3.3 15.7',
  arabicList: 'M8.5 5.5 H16.5 M8.5 10 H16.5 M8.5 14.5 H16.5 M4.5 3.8 V6.8 M3 4.6 L4.5 6.8 M3.2 9 V12 H5.4 M5.2 14 A1.2 1.2 0 1 0 5.21 14',
  heading: 'M5 4.5 V15.5 M15 4.5 V15.5 M5 10 H15',
  quote: 'M3.8 7 H8 V11.5 L6 15 M11.8 7 H16 V11.5 L14 15',
  pageBreak: 'M3.5 7 H16.5 M3.5 13 H16.5 M4 10 H6 M9 10 H11 M14 10 H16',
  superscript: 'M3.5 15.5 L9.5 7.5 M9.5 15.5 L3.5 7.5 M12.5 5.5 C12.5 3.7 15.5 3.7 15.5 5.4 C15.5 6.5 12.5 7.4 12.5 8.4 H16',
  subscript: 'M3.5 11.5 L9.5 3.5 M9.5 11.5 L3.5 3.5 M12.5 14.5 C12.5 12.7 15.5 12.7 15.5 14.4 C15.5 15.5 12.5 16.4 12.5 17.4 H16',
  marker: 'M4 17 H16.5 M6.5 13.5 L13 6.5 L15.8 9.3 L9 15 H6.5 Z M13 6.5 L12 5.5',
  lineSpacing: 'M8 4.5 H16.5 M8 10 H16.5 M8 15.5 H16.5 M4.5 4 V16 M3 5.5 L4.5 4 L6 5.5 M3 14.5 L4.5 16 L6 14.5',
  cells: 'M3.5 4.5 H16.5 V15.5 H3.5 Z M3.5 10 H16.5 M10 4.5 V15.5 M12.5 7 L14.2 8.6 L12.5 8.6',
  shading: 'M4.2 10.6 L9.6 5.2 L15 10.6 L10.2 15.4 Z M4 17 H16',
});
export { icon, warraqMark, hasIcon };
