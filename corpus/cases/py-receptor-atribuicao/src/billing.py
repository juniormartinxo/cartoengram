from models import Invoice, Receipt


def invoice_total():
    doc = Invoice()
    return doc.total()


def receipt_total():
    doc = Receipt()
    return doc.total()
