import { Table, TableBody, TableCell, TableHeader, TableHeaderCell, TableRow } from '@astryxdesign/core/Table'

export type Column = { key: string; header: string; width?: number; end?: boolean }

/** The first column is each row's header, so a screen reader names every figure. */
export default function DataTable(props: {
  label: string
  columns: Column[]
  rows: Record<string, string>[]
}) {
  const { label, columns, rows } = props
  const style = ({ width, end }: Column) => ({ width, textAlign: end ? 'end' : 'start' }) as const
  return (
    <Table aria-label={label} density="compact" textOverflow="wrap">
      <TableHeader>
        <TableRow>
          {columns.map((column) => (
            <TableHeaderCell key={column.key} scope="col" style={style(column)}>
              {column.header}
            </TableHeaderCell>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row, at) => (
          <TableRow key={row.id}>
            {columns.map((column, i) =>
              i === 0 ? (
                <TableHeaderCell key={column.key}
                  scope="row"
                  // a row header is data here, not a heading
                  style={{
                    ...style(column),
                    fontWeight: 'normal',
                    color: 'var(--color-text-primary)',
                    ...(at === rows.length - 1 && { borderBlockEnd: 'none' }),
                  }}
                >
                  {row[column.key]}
                </TableHeaderCell>
              ) : (
                <TableCell key={column.key} style={style(column)}>
                  {row[column.key]}
                </TableCell>
              ),
            )}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}
