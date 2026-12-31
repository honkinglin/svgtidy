# Plugins

What each plugin does, in the order they run. The examples show one plugin at a time; together they
run again and again until the output stops getting smaller.

Turn plugins on and off with `enable` and `disable`
([configuration](../README.md#configuration)). Plugins with parameters
have an option of their own.

<!-- tests/docs_test.rs checks this file. After a change, `UPDATE_DOCS=1 cargo test --test docs_test`
writes the output of the examples. -->

## Document

### removeDoctype

_On by default._

Removes the `<!DOCTYPE>`. A document whose entities are used gets their values.

Before:

```svg
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd"><svg><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeXMLProcInst

_On by default._

Removes `<?xml ... ?>`.

Before:

```svg
<?xml version="1.0" encoding="utf-8"?><svg><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeComments

_On by default._

Removes comments.

Before:

```svg
<svg><!-- Layer 1 --><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeMetadata

_On by default._

Removes `<metadata>`.

Before:

```svg
<svg><metadata>Made by hand</metadata><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeTitle

_On by default._

Removes `<title>`. Browsers show it as a tooltip and screen readers read it: turn this off if the image is inlined and has no other label.

Before:

```svg
<svg><title>Home</title><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeDesc

_On by default._

Removes `<desc>`. The same applies as for `removeTitle`.

Before:

```svg
<svg><desc>Created with Sketch.</desc><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeEditorsNSData

_On by default._

Removes elements and attributes of editors, such as Inkscape, Illustrator and Sketch.

Before:

```svg
<svg xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"><g inkscape:label="Layer 1"><path d="M0 0h9"/></g></svg>
```

After:

```svg
<svg><g><path d="M0 0h9"/></g></svg>
```

### removeScriptElement

_On by default._

Removes `<script>`, event handlers and `javascript:` links.

Before:

```svg
<svg><script>alert(1)</script><path d="M0 0h9" onclick="run()"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeRasterImages

_Off by default._

Removes embedded images. They are part of the drawing, so this is only useful for icons that should not have any.

Before:

```svg
<svg><image href="photo.png" width="9" height="9"/><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

## Styles

### removeStyleElement

_Off by default._

Removes `<style>`, for images that are styled by the page.

Before:

```svg
<svg><style>.a{fill:red}</style><path class="a" d="M0 0h9"/></svg>
```

After:

```svg
<svg><path class="a" d="M0 0h9"/></svg>
```

### mergeStyles

_On by default._

Joins several `<style>` elements.

Before:

```svg
<svg><style>.a{fill:red}</style><style>.b{fill:#00f}</style><path class="a b" d="M0 0h9"/></svg>
```

After:

```svg
<svg><style>.a{fill:red}
.b{fill:#00f}</style><path class="a b" d="M0 0h9"/></svg>
```

### minifyStyles

_On by default._

Removes comments and spaces from stylesheets and `style` attributes. CSS that it does not fully understand is left as it is.

Before:

```svg
<svg><style>/* red */ .a { fill : red ; }</style><path class="a" d="M0 0h9"/></svg>
```

After:

```svg
<svg><style>.a{fill:red}</style><path class="a" d="M0 0h9"/></svg>
```

### inlineStyles

_On by default._

Moves rules of a stylesheet to the elements, if that gives the same result.

Before:

```svg
<svg><style>.a{fill:red}</style><path class="a" d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9" style="fill:red"/></svg>
```

### convertStyleToAttrs

_Off by default._

Converts `style` to attributes. Attributes lose against any rule of a stylesheet, so nothing changes if the file has one, and the page should not style the image either.

Before:

```svg
<svg><path d="M0 0h9" style="fill:red;stroke:#000"/></svg>
```

After:

```svg
<svg><path d="M0 0h9" fill="red" stroke="#000"/></svg>
```

## Attributes

### cleanupAttrs

_On by default._

Removes line breaks and repeated spaces from attributes.

Before:

```svg
<svg><path class=" a   b " d="M0 0h9"/></svg>
```

After:

```svg
<svg><path class="a b" d="M0 0h9"/></svg>
```

### cleanupEnableBackground

_On by default._

Removes `enable-background` from the root element if it covers the whole image and there are no filters. On masks and patterns it becomes `new`.

Before:

```svg
<svg width="9" height="9" enable-background="new 0 0 9 9"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg width="9" height="9"><path d="M0 0h9"/></svg>
```

### removeXlink

_Off by default._

Replaces `xlink:href` with `href`. Programs without support for SVG 2 only know `xlink:href`.

Before:

```svg
<svg xmlns:xlink="http://www.w3.org/1999/xlink"><path id="a" d="M0 0h9"/><use xlink:href="#a"/></svg>
```

After:

```svg
<svg xmlns:xlink="http://www.w3.org/1999/xlink"><path id="a" d="M0 0h9"/><use href="#a"/></svg>
```

### removeViewBox

_Off by default._

Removes a `viewBox` that is the same as `width` and `height`. The image can not be resized with CSS then.

Before:

```svg
<svg width="24" height="24" viewBox="0 0 24 24"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg width="24" height="24"><path d="M0 0h9"/></svg>
```

### removeXMLNS

_Off by default._

Removes `xmlns`, for SVG that is inlined in HTML. A file does not work as an image without it.

Before:

```svg
<svg xmlns="http://www.w3.org/2000/svg"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeDeprecatedAttrs

_On by default._

Removes attributes of the root element that no renderer looks at.

Before:

```svg
<svg version="1.1" baseProfile="full"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeDimensions

_Off by default._

Removes `width` and `height` if there is a `viewBox`. The image then fills its container instead of having a size of its own.

Before:

```svg
<svg width="24" height="24" viewBox="0 0 48 48"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg viewBox="0 0 48 48"><path d="M0 0h9"/></svg>
```

### removeEmptyAttrs

_On by default._

Removes attributes without a value.

Before:

```svg
<svg><path d="M0 0h9" class=""/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### convertColors

_On by default._

Writes colors in the shortest way.

Before:

```svg
<svg><path d="M0 0h9" fill="rgb(255, 0, 255)" stroke="black"/></svg>
```

After:

```svg
<svg><path d="M0 0h9" fill="#f0f" stroke="#000"/></svg>
```

### cleanupNumericValues

_On by default._

Rounds numbers, and removes `px` and zeros that are not needed.

Before:

```svg
<svg><rect width="10.00px" height="0.123456"/></svg>
```

After:

```svg
<svg><rect width="10" height=".123"/></svg>
```

### cleanupListOfValues

_On by default._

The same for lists of numbers, such as `points` and `viewBox`.

Before:

```svg
<svg viewBox="0.00 0.00 24.00 24.00"><polygon points="0.1234567,0 9.5000,0 9,9"/></svg>
```

After:

```svg
<svg viewBox="0 0 24 24"><polygon points=".123 0 9.5 0 9 9"/></svg>
```

### removeUselessStrokeAndFill

_On by default._

Removes attributes of strokes and fills that are not painted, and shapes that paint nothing at all.

Before:

```svg
<svg><path d="M0 0h9v9z" stroke="none" stroke-width="2"/><path d="M0 9h9v9z" fill="none" stroke="none"/></svg>
```

After:

```svg
<svg><path d="M0 0h9v9z"/></svg>
```

### convertOneStopGradients

_On by default._

Replaces gradients of a single color with that color.

Before:

```svg
<svg><linearGradient id="a"><stop stop-color="red"/></linearGradient><path d="M0 0h9v9z" fill="url(#a)"/></svg>
```

After:

```svg
<svg><linearGradient id="a"><stop stop-color="red"/></linearGradient><path d="M0 0h9v9z" fill="red"/></svg>
```

## Elements and ids

### removeHiddenElems

_On by default._

Removes elements that are not drawn, for example with `display="none"` or without a size.

Before:

```svg
<svg><path d="M0 0h9" display="none"/><rect width="0" height="9"/><path d="M0 9h9"/></svg>
```

After:

```svg
<svg><path d="M0 9h9"/></svg>
```

### removeEmptyText

_On by default._

Removes spaces and line breaks between elements, unless `xml:space="preserve"` is set.

Before:

```svg
<svg>
  <path d="M0 0h9"/>
</svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### removeUselessDefs

_On by default._

Removes what is in `<defs>` and has no `id`, or an `id` that is not used.

Before:

```svg
<svg><defs><path id="a" d="M0 0h9"/></defs><path d="M0 9h9"/></svg>
```

After:

```svg
<svg><path d="M0 9h9"/></svg>
```

### removeEmptyContainers

_On by default._

Removes groups and other containers without content.

Before:

```svg
<svg><g><g/></g><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### cleanupIds

_On by default._

Removes ids that nothing refers to, and shortens the others. Ids of symbols that the file does not use are kept, since sprites are used from outside. With a `<style>`, all ids are kept.

Parameters: `preserve` and `preservePrefixes` list ids to keep as they are; `remove: false` and `minify: false` turn off one half.

```json
{ "cleanupIds": { "preserve": ["logo"] } }
```

Before:

```svg
<svg><path id="unused" d="M0 0h9"/><path id="logo" d="M0 3h9"/><path id="shape" d="M0 6h9"/><use href="#shape" y="9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/><path id="logo" d="M0 3h9"/><path id="a" d="M0 6h9"/><use href="#a" y="9"/></svg>
```

### removeNonInheritableGroupAttrs

_On by default._

Removes attributes of groups that have no effect there, such as `stop-color` and `flood-opacity`.

Before:

```svg
<svg><g stop-color="red"><path d="M0 0h9"/><path d="M0 9h9"/></g></svg>
```

After:

```svg
<svg><g><path d="M0 0h9"/><path d="M0 9h9"/></g></svg>
```

### removeUnknownsAndDefaults

_On by default._

Removes attributes that have their default value, if no other value would be inherited.

Before:

```svg
<svg><rect x="0" y="0" width="9" height="9" fill-opacity="1" stroke-width="1"/></svg>
```

After:

```svg
<svg><rect width="9" height="9"/></svg>
```

## Groups, shapes and paths

### convertTransform

_On by default._

Combines transforms and writes them in the shortest way.

Before:

```svg
<svg><g transform="translate(10, 0) scale(2, 2) translate(-5, 0)"><path d="M0 0h9"/></g></svg>
```

After:

```svg
<svg><g transform="scale(2)"><path d="M0 0h9"/></g></svg>
```

### moveElemsAttrsToGroup

_On by default._

Moves attributes that all children of a group share to the group.

Before:

```svg
<svg><g><path d="M0 0h9" stroke="red"/><path d="M0 9h9" stroke="red"/></g></svg>
```

After:

```svg
<svg><g stroke="red"><path d="M0 0h9"/><path d="M0 9h9"/></g></svg>
```

### moveGroupAttrsToElems

_On by default._

Moves the transform of a group to its only child, so that `collapseGroups` can remove the group.

Before:

```svg
<svg><g transform="scale(2)"><path d="M0 0h9"/></g></svg>
```

After:

```svg
<svg><g><path d="M0 0h9" transform="scale(2)"/></g></svg>
```

### collapseGroups

_On by default._

Removes groups that are not needed. The attributes of a group with one child move to the child.

Before:

```svg
<svg><g><g fill="red"><path d="M0 0h9v9z"/></g></g></svg>
```

After:

```svg
<svg><path d="M0 0h9v9z" fill="red"/></svg>
```

### convertEllipseToCircle

_On by default._

Converts ellipses with two equal radii.

Before:

```svg
<svg><ellipse rx="5" ry="5"/></svg>
```

After:

```svg
<svg><circle r="5"/></svg>
```

### convertShapeToPath

_On by default._

Converts rectangles, lines and polygons to paths.

Before:

```svg
<svg><rect x="1" y="2" width="8" height="9"/><polygon points="0 0 9 0 9 9"/></svg>
```

After:

```svg
<svg><path d="M1 2h8v9h-8z"/><path d="M0 0L9 0L9 9z"/></svg>
```

### reusePaths

_Off by default._

Replaces repeated paths with `<use>`. Compression finds repetitions, too, so this helps most if files are not compressed.

Before:

```svg
<svg><g fill="red"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z"/></g><g fill="#00f"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z"/></g></svg>
```

After:

```svg
<svg><g fill="red"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20z" id="r0"/></g><g fill="#00f"><use href="#r0"/></g></svg>
```

### mergePaths

_On by default._

Joins paths with the same attributes, if they do not overlap or if they only have an opaque stroke.

Before:

```svg
<svg><path d="M0 0h9v9z"/><path d="M20 0h9v9z"/></svg>
```

After:

```svg
<svg><path d="M0 0h9v9zM20 0h9v9z"/></svg>
```

### convertPathData

_On by default._

Writes path data in the shortest way: relative or absolute commands, shorthands, arcs and lines instead of curves, and a `transform` applied to the coordinates. Coordinates are rounded to `precision` decimals, and to more where a transform magnifies them.

Before:

```svg
<svg><path d="M 10.00 10.00 L 20.00 10.00 L 20.00 20.12345 L 10.00 10.00 Z"/><path d="M5 5 L9 9" transform="translate(10 20)"/></svg>
```

After:

```svg
<svg><path d="M10 10h10v10.123z"/><path d="M15 25l4 4"/></svg>
```

### removeOffCanvasPaths

_Off by default._

Removes paths outside of the `viewBox`. They would show up with `overflow="visible"` or if the image is stretched.

Before:

```svg
<svg viewBox="0 0 24 24"><path d="M0 0h9v9z"/><path d="M50 0h9v9z"/></svg>
```

After:

```svg
<svg viewBox="0 0 24 24"><path d="M0 0h9v9z"/></svg>
```

## Finishing

### removeUnusedNS

_On by default._

Removes namespaces that are not used.

Before:

```svg
<svg xmlns:xlink="http://www.w3.org/1999/xlink"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/></svg>
```

### sortAttrs

_On by default._

Sorts attributes, which makes files compress better.

Before:

```svg
<svg><path stroke="red" fill="none" d="M0 0h9"/></svg>
```

After:

```svg
<svg><path d="M0 0h9" fill="none" stroke="red"/></svg>
```

### sortDefsChildren

_On by default._

Sorts the children of `<defs>`, for the same reason.

Before:

```svg
<svg><defs><path id="a"/><circle id="b" r="1"/><path id="c"/></defs></svg>
```

After:

```svg
<svg><defs><circle id="b" r="1"/><path id="a"/><path id="c"/></defs></svg>
```

## With parameters

### prefixIds

_Runs if its parameters are set._

Puts a prefix in front of all ids and class names, so that several images can be inlined in one page.

```json
{ "prefixIds": "home-" }
```

Before:

```svg
<svg><style>.a{fill:red}</style><path id="b" class="a" d="M0 0h9"/><use href="#b"/></svg>
```

After:

```svg
<svg><style>.home-a{fill:red}</style><path id="home-b" class="home-a" d="M0 0h9"/><use href="#home-b"/></svg>
```

### removeAttrs

_Runs if its parameters are set._

Removes attributes, given as `attribute` or `element:attribute`. `*` stands for any characters.

```json
{ "removeAttrs": ["data-*", "path:fill"] }
```

Before:

```svg
<svg><path data-name="a" fill="red" d="M0 0h9"/><circle fill="red" r="5"/></svg>
```

After:

```svg
<svg><path d="M0 0h9"/><circle fill="red" r="5"/></svg>
```

### removeElementsByAttr

_Runs if its parameters are set._

Removes elements with one of these ids or classes.

```json
{ "removeElementsByAttr": { "id": ["bg"], "class": ["guide"] } }
```

Before:

```svg
<svg><path id="bg" d="M0 0h9"/><path class="guide big" d="M0 3h9"/><path d="M0 6h9"/></svg>
```

After:

```svg
<svg><path d="M0 6h9"/></svg>
```

### addAttributesToSVGElement

_Runs if its parameters are set._

Adds attributes to the root element, unless it has them already.

```json
{ "addAttributesToSVGElement": { "aria-hidden": "true" } }
```

Before:

```svg
<svg><path d="M0 0h9"/></svg>
```

After:

```svg
<svg aria-hidden="true"><path d="M0 0h9"/></svg>
```

### addClassesToSVGElement

_Runs if its parameters are set._

Adds classes to the root element.

```json
{ "addClassesToSVGElement": ["icon"] }
```

Before:

```svg
<svg class="a"><path d="M0 0h9"/></svg>
```

After:

```svg
<svg class="a icon"><path d="M0 0h9"/></svg>
```
