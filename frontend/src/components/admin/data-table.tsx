"use client";

import {
  flexRender,
  getCoreRowModel,
  getSortedRowModel,
  useReactTable,
  type ColumnDef,
  type SortingState,
  type Updater,
} from "@tanstack/react-table";
import { ArrowDownIcon, ArrowUpIcon } from "lucide-react";
import { useState } from "react";

import { cn } from "@/lib/utils";

type Props<Row> = {
  data: Row[];
  columns: ColumnDef<Row, unknown>[];
  /** Accessible table name. */
  label: string;
  emptyMessage: string;
  /** Below `sm` the same rows render as cards, so nothing needs horizontal scrolling. */
  renderCard: (row: Row) => React.ReactNode;
  initialSorting?: SortingState;
  /**
   * When set, sorting is delegated to the server (F-23): the table reports the requested sort
   * instead of reordering the rows it already has, so ordering applies to the whole dataset.
   */
  sorting?: SortingState;
  onSortingChange?: (updater: Updater<SortingState>) => void;
};

/**
 * Small wrapper around TanStack Table: a data table plus a card list for phones. Actions live in
 * the column definitions of each table.
 *
 * Sorting is client-side by default (small, fully-fetched lists). Admin tables pass
 * `sorting`/`onSortingChange` together with `manualSorting` behaviour via those props: the parent
 * writes the choice to the URL and the Server Component refetches with server-side ordering.
 */
export function DataTable<Row>({
  data,
  columns,
  label,
  emptyMessage,
  renderCard,
  initialSorting = [],
  sorting,
  onSortingChange,
}: Props<Row>) {
  const [localSorting, setLocalSorting] = useState<SortingState>(initialSorting);
  const manualSorting = sorting !== undefined;
  const sortingState = sorting ?? localSorting;
  const handleSortingChange = onSortingChange ?? setLocalSorting;

  // TanStack Table returns functions the React Compiler cannot memoize; the table is the only
  // consumer and re-renders on every sort change anyway.
  // eslint-disable-next-line react-hooks/incompatible-library
  const table = useReactTable({
    data,
    columns,
    state: { sorting: sortingState },
    onSortingChange: handleSortingChange,
    manualSorting,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
  });

  if (data.length === 0) {
    return <p className="text-sm text-muted-foreground">{emptyMessage}</p>;
  }

  return (
    <>
      <div className="hidden overflow-x-auto rounded-xl border border-border sm:block">
        <table aria-label={label} className="w-full border-collapse text-sm">
          <thead className="bg-muted/40">
            {table.getHeaderGroups().map((headerGroup) => (
              <tr key={headerGroup.id}>
                {headerGroup.headers.map((header) => {
                  const sorted = header.column.getIsSorted();
                  return (
                    <th
                      key={header.id}
                      scope="col"
                      className="px-3 py-2 text-left text-xs font-medium text-muted-foreground"
                    >
                      {header.column.getCanSort() ? (
                        <button
                          type="button"
                          onClick={header.column.getToggleSortingHandler()}
                          className="inline-flex items-center gap-1 hover:text-foreground"
                        >
                          {flexRender(header.column.columnDef.header, header.getContext())}
                          {sorted === "asc" ? (
                            <ArrowUpIcon aria-hidden="true" className="size-3" />
                          ) : sorted === "desc" ? (
                            <ArrowDownIcon aria-hidden="true" className="size-3" />
                          ) : null}
                        </button>
                      ) : (
                        flexRender(header.column.columnDef.header, header.getContext())
                      )}
                    </th>
                  );
                })}
              </tr>
            ))}
          </thead>
          <tbody className="divide-y divide-border">
            {table.getRowModel().rows.map((row) => (
              <tr key={row.id} className="align-top">
                {row.getVisibleCells().map((cell) => (
                  <td key={cell.id} className={cn("px-3 py-2")}>
                    {flexRender(cell.column.columnDef.cell, cell.getContext())}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <ul aria-label={label} className="flex flex-col gap-2 sm:hidden">
        {table.getRowModel().rows.map((row) => (
          <li key={row.id} className="rounded-xl border border-border p-(--density-inset)">
            {renderCard(row.original)}
          </li>
        ))}
      </ul>
    </>
  );
}
