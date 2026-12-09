/** The start's arrival: none when the campaign has no start, or its start names none (the start's own checks say
 *  more, in the campaign's content module). */
export declare function readBegin(read?: (file: string) => string): {
    map: string;
    start: string;
} | undefined;
