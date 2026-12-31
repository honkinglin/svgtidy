/** A compact data URL: only the characters that need it are percent-encoded. */
export function toDataUrl(svg) {
    let text = svg.trim();
    if (!text.includes("'")) text = text.replace(/"/g, "'");
    const encoded = text.replace(/[\s%#<>"\\{}|^`[\]]/g, (c) =>
        c === ' ' ? '%20' : '%' + c.charCodeAt(0).toString(16).padStart(2, '0'),
    );
    return `data:image/svg+xml,${encoded}`;
}
