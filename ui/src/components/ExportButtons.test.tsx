import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { fakeBackend } from '../testApi'
import ExportButtons from './ExportButtons'

const desk = vi.hoisted(() => ({ inDesktop: false, saveExport: vi.fn() }))
vi.mock('../desktop', () => ({
  inDesktop: () => desk.inDesktop,
  backendInfo: async () => ({ state: 'external' }),
  saveExport: desk.saveExport,
}))

const clicked: string[] = []
beforeEach(() => {
  clicked.length = 0
  desk.saveExport.mockReset()
  URL.createObjectURL = vi.fn(() => 'blob:x')
  URL.revokeObjectURL = vi.fn()
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    clicked.push(this.download)
  })
})
afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

function show(status = 200) {
  fakeBackend({ 'GET /api/export': () => new Response('abc', { status }) })
  render(<ExportButtons />)
}
const click = (name: RegExp) => fireEvent.click(screen.getByRole('button', { name }))

it.each([
  [/export json/i, 'kabtak-export.json'],
  [/export csv/i, 'kabtak-export-csv.zip'],
])('%s downloads a file in the browser', async (name, file) => {
  desk.inDesktop = false
  show()
  click(name)
  expect(await screen.findByText(`Downloaded ${file}.`)).toBeInTheDocument()
  expect(clicked).toEqual([file])
})

it('hands the bytes to the desktop shell and says where they went', async () => {
  desk.inDesktop = true
  desk.saveExport.mockResolvedValue('C:\\Downloads\\a.zip')
  show()
  click(/export csv/i)
  expect(await screen.findByText('Saved to C:\\Downloads\\a.zip')).toBeInTheDocument()
  const [format, bytes] = desk.saveExport.mock.calls[0]
  expect([format, [...bytes]]).toEqual(['csv', [97, 98, 99]])
  expect(clicked).toEqual([])
})

it('says why an export failed', async () => {
  desk.inDesktop = false
  show(500)
  click(/export json/i)
  expect(await screen.findByRole('alert')).toHaveTextContent('Export failed')
})
